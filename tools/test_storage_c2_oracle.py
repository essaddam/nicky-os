import copy
from datetime import datetime
import unittest

from storage_c2_oracle.errors import OracleError
from storage_c2_oracle.temporal import validate_temporal
from storage_c2_oracle.compare import scalar


def ms(iso):
    return int(datetime.fromisoformat(iso.replace("Z", "+00:00")).timestamp() * 1000)


def record(path, now="2026-10-21T17:10:00Z", answer=None):
    return {"path": path, "request_started_ms": ms(now), "body_received_ms": ms(now) + 10,
            "status": 200, "answer": answer}


def hours():
    starts = [ms(value) for value in ["2026-10-21T15:00:00Z", "2026-10-21T16:00:00Z", "2026-10-21T17:00:00Z"]]
    return record("/api/energy/series?step=hour&count=3", answer={
        "step": "hour", "from": starts[0], "to": ms("2026-10-21T18:00:00Z"),
        "buckets": [{"start": start, "meters": {}} for start in starts]})


def summary(now="2026-10-21T17:10:00Z", projection=True):
    bounds = {"today": ("2026-10-20T22:00:00Z", "2026-10-21T22:00:00Z"),
              "yesterday": ("2026-10-19T22:00:00Z", "2026-10-20T22:00:00Z"),
              "month": ("2026-09-30T22:00:00Z", "2026-10-31T23:00:00Z"),
              "last_month": ("2026-08-31T22:00:00Z", "2026-09-30T22:00:00Z")}
    body = {key: {"from": ms(lo), "to": ms(hi)} for key, (lo, hi) in bounds.items()}
    if projection:
        body["month_projection"] = {"kwh": 1.0}
    return record("/api/energy", now, body)


class TemporalWitnesses(unittest.TestCase):
    def test_three_utc_hours(self):
        frame = validate_temporal(hours())
        self.assertEqual(frame.step, "hour")
        self.assertEqual(frame.from_ms, ms("2026-10-21T15:00:00Z"))
        self.assertEqual(len(frame.starts), 3)

    def test_spring_day_is_23_hours(self):
        starts = [ms("2026-03-27T23:00:00Z"), ms("2026-03-28T23:00:00Z")]
        item = record("/api/energy/series?step=day&count=2", "2026-03-29T12:00:00Z", {
            "step": "day", "from": starts[0], "to": ms("2026-03-29T22:00:00Z"),
            "buckets": [{"start": start, "meters": {}} for start in starts]})
        frame = validate_temporal(item)
        self.assertEqual(frame.to_ms - frame.starts[-1], 23 * 3_600_000)

    def test_required_projection_is_present(self):
        self.assertTrue(validate_temporal(summary()).projection_required)


class TemporalCounterexamples(unittest.TestCase):
    def test_wrong_period_with_exact_sums_is_rejected(self):
        item = hours()
        item["answer"]["from"] -= 3_600_000
        item["answer"]["to"] -= 3_600_000
        for bucket in item["answer"]["buckets"]:
            bucket["start"] -= 3_600_000
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_response_step_must_match_url(self):
        item = hours()
        item["answer"]["step"] = "day"
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_count_is_derived_from_url(self):
        item = hours()
        item["answer"]["buckets"].pop()
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_bucket_shift_cannot_be_accepted_from_response(self):
        item = hours()
        item["answer"]["buckets"][1]["start"] += 1
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_summary_wrong_month_is_rejected(self):
        item = summary()
        item["answer"]["month"]["from"] = ms("2026-08-31T22:00:00Z")
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_required_projection_cannot_be_omitted(self):
        with self.assertRaises(OracleError):
            validate_temporal(summary(projection=False))

    def test_projection_is_absent_before_first_24_hours(self):
        item = summary("2026-10-01T10:00:00Z")
        item["answer"]["today"] = {"from": ms("2026-09-30T22:00:00Z"), "to": ms("2026-10-01T22:00:00Z")}
        item["answer"]["yesterday"] = {"from": ms("2026-09-29T22:00:00Z"), "to": ms("2026-09-30T22:00:00Z")}
        with self.assertRaises(OracleError):
            validate_temporal(item)


class ScalarContract(unittest.TestCase):
    def test_raw_integer_witness(self):
        scalar(42, 42, "raw")

    def test_average_allows_only_the_preserved_numeric_tolerance(self):
        scalar(1.0, 1.0 + 2e-14, "average")

    def test_raw_int_does_not_turn_into_float(self):
        with self.assertRaises(OracleError):
            scalar(42, 42.0, "raw")

    def test_timestamp_does_not_turn_into_float(self):
        with self.assertRaises(OracleError):
            scalar(1792602000000, 1792602000000.0, "integer")

    def test_selected_minimum_is_exact_not_an_average(self):
        with self.assertRaises(OracleError):
            scalar(1.0, 1.0 + 1e-12, "number")

    def test_large_raw_integer_cannot_be_rounded_to_a_float(self):
        with self.assertRaises(OracleError):
            scalar((1 << 60) + 1, float(1 << 60), "raw")


if __name__ == "__main__":
    unittest.main()
