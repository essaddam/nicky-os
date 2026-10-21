import copy
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest


SPEC = importlib.util.spec_from_file_location("storage_native_c2", Path(__file__).with_name("storage-native-c2.py"))
BENCH = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BENCH)
HOUR = BENCH.HOUR_MS
NOW = 1000 * HOUR + 1234


def metadata():
    value = {"to": 1000 * HOUR, "energy_to": 1000 * HOUR,
             "energy_from": 800 * HOUR, "events_from": 256 * HOUR}
    return {"sqlite": value, "turso": copy.deepcopy(value)}


class QualificationPreparationTests(unittest.TestCase):
    def test_recent_completed_hour_and_full_event_window_are_accepted(self):
        BENCH.require_fresh_fixtures(metadata(), NOW)

    def test_one_stale_backend_is_refused_before_any_measurement(self):
        values = metadata()
        values["turso"]["energy_to"] -= HOUR
        with self.assertRaisesRegex(RuntimeError, "turso: stale fixture"):
            BENCH.require_fresh_fixtures(values, NOW)

    def test_stale_or_future_raw_anchor_is_refused(self):
        for anchor in [999 * HOUR, 1001 * HOUR]:
            values = metadata()
            values["sqlite"]["to"] = anchor
            with self.assertRaisesRegex(RuntimeError, "stale fixture"):
                BENCH.require_fresh_fixtures(values, NOW)

    def test_missing_completed_energy_hours_are_refused(self):
        values = metadata()
        values["sqlite"]["energy_from"] = 834 * HOUR
        with self.assertRaisesRegex(RuntimeError, "incomplete completed hours"):
            BENCH.require_fresh_fixtures(values, NOW)

    def test_short_or_missing_thirty_day_event_window_is_refused(self):
        for present in [True, False]:
            values = metadata()
            if present:
                values["turso"]["events_from"] = NOW - 719 * HOUR
            else:
                del values["turso"]["events_from"]
            with self.assertRaisesRegex(RuntimeError, "incomplete thirty-day"):
                BENCH.require_fresh_fixtures(values, NOW)

    def test_trace_preserves_full_response_bounds_and_sample_identity(self):
        answer = {"from": 10, "to": 20, "total": 3,
                  "raw": [[12, "ready"]], "before": [8, 1],
                  "buckets": [{"ts": 15, "avg": 2.5, "count": 2}]}
        phase = {"round": 2, "case": "events_720h", "kind": "measurement", "sample": 100}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "responses.jsonl"
            for backend in ["sqlite", "turso"]:
                BENCH.trace_response(path, backend, "/api/history?hours=720", phase,
                                     11, 21, 1.25, answer, 123)
            rows = [json.loads(line) for line in path.read_text().splitlines()]
            self.assertEqual([row["backend"] for row in rows], ["sqlite", "turso"])
            for row in rows:
                self.assertEqual(row["answer"], answer)
                self.assertEqual(row["phase"], phase)
                self.assertEqual((row["request_started_ms"], row["body_received_ms"]), (11, 21))
                self.assertEqual((row["duration_ms"], row["response_bytes"]), (1.25, 123))
                self.assertEqual(row["status"], 200)
            self.assertEqual(BENCH.file_sha256(path), hashlib.sha256(path.read_bytes()).hexdigest())

    def test_trace_keeps_an_application_failure_instead_of_losing_its_body(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "responses.jsonl"
            answer = {"error": "synthetic failure"}
            BENCH.trace_response(path, "turso", "/api/history", {}, 11, 21, 1, answer, 30, 500)
            row = json.loads(path.read_text())
            self.assertEqual(row["status"], 500)
            self.assertEqual(row["answer"], answer)


if __name__ == "__main__":
    unittest.main()
