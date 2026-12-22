"""Fictional full response witnesses, independent of historical campaign files."""
import copy
import sqlite3
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime
from types import SimpleNamespace

from storage_c2_oracle.errors import OracleError
from storage_c2_oracle.verify import verify


class Bodies(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript("""
            CREATE TABLE points(id INTEGER,point TEXT);
            CREATE TABLE samples(point_id INTEGER,ts INTEGER,kind TEXT,num REAL,txt TEXT);
            CREATE TABLE energy_hour(meter TEXT,hour INTEGER,kwh REAL,cost REAL);
            INSERT INTO points VALUES(1,'fixture:m/value');
            INSERT INTO samples VALUES(1,3600000,'i',7,NULL);
            INSERT INTO energy_hour VALUES('meter0',3600000,2.5,0.5);
        """)
        self.reference = SimpleNamespace(history=self.db, energy=self.db, backend="sqlite")
        self.config = {"fixture_kind": "synthetic-c2-v1", "timezone": "UTC", "currency": "€",
                       "meters": [{"id": "meter0", "name": "Meter0", "point": "fixture:meter0/e", "role": "total"}]}
        self.history = {"status": 200, "path": "/api/history?point=fixture:m/value&hours=1&points=10",
                        "request_started_ms": 7200000, "body_received_ms": 7200000,
                        "answer": {"point": "fixture:m/value", "from": 3600000, "to": 7200000, "total": 1,
                                   "before": None, "first": [3600000, 7], "last": [3600000, 7],
                                   "raw": [[3600000, 7]], "buckets": [], "truncated": False}}
        self.energy = {"status": 200, "path": "/api/energy/series?step=hour&count=1",
                       "request_started_ms": 3600000, "body_received_ms": 3600000,
                       "answer": {"step": "hour", "from": 3600000, "to": 7200000,
                                  "currency": "€", "timezone": "UTC", "meters": self.config["meters"],
                                  "buckets": [{"start": 3600000, "meters": {"meter0": {"kwh": 2.5, "cost": 0.5}}}]}}

    def test_known_whole_history_and_energy(self):
        verify(self.history, self.reference, self.config)
        verify(self.energy, self.reference, self.config)

    def test_raw_integer_cannot_become_float(self):
        record = copy.deepcopy(self.history)
        record["answer"]["raw"][0][1] = 7.0
        with self.assertRaises(OracleError):
            verify(record, self.reference, self.config)

    def test_wrong_total_rejected(self):
        record = copy.deepcopy(self.history)
        record["answer"]["total"] = 0
        with self.assertRaises(OracleError):
            verify(record, self.reference, self.config)

    def test_unknown_field_rejected(self):
        record = copy.deepcopy(self.history)
        record["answer"]["extra"] = True
        with self.assertRaises(OracleError):
            verify(record, self.reference, self.config)

    def test_wrong_amount_and_currency_rejected(self):
        for change in ["amount", "currency", "timezone", "meters"]:
            record = copy.deepcopy(self.energy)
            if change == "amount":
                record["answer"]["buckets"][0]["meters"]["meter0"]["kwh"] += 1e-12
            else:
                record["answer"][change] = [] if change == "meters" else "wrong"
            with self.assertRaises(OracleError, msg=change):
                verify(record, self.reference, self.config)

    def test_unsupported_live_configuration_rejected(self):
        config = dict(self.config, live={"point": "fixture:m/power"})
        with self.assertRaises(OracleError):
            verify(self.energy, self.reference, config)

    def test_only_bucket_average_has_a_tolerance(self):
        for index in range(1, 11):
            self.db.execute("INSERT INTO samples VALUES(1,?,'i',?,NULL)", (3600000 + index, 7 + index))
        record = copy.deepcopy(self.history)
        record["answer"].update(total=11, last=[3600010, 17], raw=[],
                                buckets=[{"ts": 3600000, "avg": 12.0 + 5e-10, "min": 7.0, "max": 17.0, "count": 11}])
        verify(record, self.reference, self.config)
        record["answer"]["buckets"][0]["min"] += 1e-10
        with self.assertRaises(OracleError):
            verify(record, self.reference, self.config)

    def summary_record(self):
        def instant(value):
            return int(datetime.fromisoformat(value + "T00:00:00+00:00").timestamp() * 1000)
        april, may, today, tomorrow, june = [instant(value) for value in ["2026-04-01", "2026-05-01", "2026-05-02", "2026-05-03", "2026-06-01"]]
        self.db.execute("INSERT INTO energy_hour VALUES('meter0',?,2.5,0.5)", (may,))
        def period(start, end, populated):
            amount = {"kwh": 2.5, "cost": 0.5} if populated else {"kwh": 0.0}
            return {"from": start, "to": end, "meters": {"meter0": amount} if populated else {}, "total": amount}
        return {"status": 200, "path": "/api/energy", "request_started_ms": today, "body_received_ms": today,
                "answer": {"currency": "€", "timezone": "UTC", "meters": self.config["meters"], "since": 3600000,
                           "today": period(today, tomorrow, False), "yesterday": period(may, today, True),
                           "month": period(may, june, True), "last_month": period(april, may, False),
                           "month_projection": {"kwh": 77.5, "cost": 15.5}}}

    def test_complete_summary_and_projection_witness(self):
        verify(self.summary_record(), self.reference, self.config)

    def test_summary_amount_and_projection_must_match_independent_values(self):
        record = self.summary_record()
        wrong = copy.deepcopy(record)
        wrong["answer"]["month"]["total"]["kwh"] = 3.0
        wrong["answer"]["month_projection"]["kwh"] = 93.0
        with self.assertRaises(OracleError):
            verify(wrong, self.reference, self.config)
        del record["answer"]["month_projection"]
        with self.assertRaises(OracleError):
            verify(record, self.reference, self.config)

    def test_costs_sum_the_priced_subset_like_the_amount_dto(self):
        from storage_c2_oracle.reference import sum_amounts
        self.assertEqual(sum_amounts([{"kwh": 1.0, "cost": 0.2}, {"kwh": 2.0}]), {"kwh": 3.0, "cost": 0.2})

    def test_cli_accepts_witness_rejects_wrong_body_and_preserves_input_bytes(self):
        with tempfile.TemporaryDirectory(prefix="moli-oracle-fictional-") as temporary:
            root = Path(temporary)
            self.db.commit()
            for filename in ["history.db", "energy.db"]:
                target = sqlite3.connect(root / filename)
                self.db.backup(target)
                target.close()
            config = root / "expected.json"
            config.write_text(json.dumps(self.config))
            for name, valid in [("witness", True), ("wrong", False)]:
                record = copy.deepcopy(self.history)
                record["backend"] = "sqlite"
                if not valid:
                    record["answer"]["raw"][0][1] = 7.0
                trace = root / (name + ".jsonl")
                trace.write_text(json.dumps(record) + "\n")
                output = root / name
                completed = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("storage-c2-oracle.py")),
                                            "--trace", str(trace), "--fixture", str(root), "--backend", "sqlite",
                                            "--expected-config", str(config), "--output", str(output)],
                                           capture_output=True, text=True, timeout=10)
                self.assertEqual(completed.returncode, 0 if valid else 1, completed.stderr)
                result = json.loads((output / "result.json").read_text())
                self.assertTrue(result["persistent_unchanged"])
                self.assertEqual(result["checked"], 1 if valid else 0)

    def turso_schema(self):
        self.db.executescript("""
            ALTER TABLE points RENAME TO catalog;
            ALTER TABLE samples RENAME TO legacy_samples;
            CREATE TABLE samples(id INTEGER PRIMARY KEY, ts INTEGER,kind TEXT,num REAL,txt TEXT);
            INSERT INTO samples SELECT (point_id * 17592186044416) + ts,ts,kind,num,txt FROM legacy_samples;
            ALTER TABLE energy_hour RENAME TO legacy_hours;
            CREATE TABLE meter_state(id INTEGER,meter TEXT);
            INSERT INTO meter_state VALUES(1,'meter0');
            CREATE TABLE energy_hour(id INTEGER PRIMARY KEY,meter_id INTEGER,hour INTEGER,kwh REAL,cost REAL);
            INSERT INTO energy_hour SELECT (hour/3600000)*1024+1,1,hour,kwh,cost FROM legacy_hours;
        """)
        self.reference.backend = "turso"

    def test_turso_named_rowid_schema_full_body_witness(self):
        self.turso_schema()
        verify(self.history, self.reference, self.config)
        verify(self.energy, self.reference, self.config)
        wrong = copy.deepcopy(self.energy)
        wrong["answer"]["buckets"][0]["meters"]["meter0"]["cost"] = 0.6
        with self.assertRaises(OracleError):
            verify(wrong, self.reference, self.config)

    def test_turso_reference_filters_exact_non_hour_bounds(self):
        from storage_c2_oracle.reference import amounts
        self.turso_schema()
        self.db.execute("INSERT INTO energy_hour VALUES(2049,1,7200000,10,2)")
        self.assertEqual(amounts(self.db, "turso", 5400000, 9000000), {"meter0": {"kwh": 10.0, "cost": 2.0}})


if __name__ == "__main__":
    unittest.main()
