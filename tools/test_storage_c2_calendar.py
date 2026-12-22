import copy
import unittest
from storage_c2_oracle.temporal import validate_temporal
from storage_c2_oracle.errors import OracleError
from test_storage_c2_oracle import ms, record, hours, summary


def series_record(step, count, now, starts, end):
    values = [ms(value) for value in starts]
    return record(f"/api/energy/series?step={step}&count={count}", now, {
        "step": step, "from": values[0], "to": ms(end),
        "buckets": [{"start": start, "meters": {}} for start in values]})


class IndependentCalendar(unittest.TestCase):
    def test_autumn_day_is_25_hours(self):
        item = series_record("day", 1, "2026-10-25T12:00:00Z",
                             ["2026-10-24T22:00:00Z"], "2026-10-25T23:00:00Z")
        frame = validate_temporal(item)
        self.assertEqual(frame.to_ms - frame.from_ms, 25 * 3_600_000)

    def test_repeated_local_hour_still_uses_utc_hour_grid(self):
        item = series_record("hour", 3, "2026-10-25T01:30:00Z",
                             ["2026-10-24T23:00:00Z", "2026-10-25T00:00:00Z", "2026-10-25T01:00:00Z"],
                             "2026-10-25T02:00:00Z")
        self.assertEqual(len(validate_temporal(item).starts), 3)

    def test_leap_february_and_month_timezone_boundary(self):
        item = series_record("month", 2, "2024-03-01T10:00:00Z",
                             ["2024-01-31T23:00:00Z", "2024-02-29T23:00:00Z"], "2024-03-31T22:00:00Z")
        self.assertEqual(validate_temporal(item).starts[1] - ms("2024-01-31T23:00:00Z"), 29 * 24 * 3_600_000)

    def test_nonexistent_midnight_starts_at_first_valid_instant(self):
        item = series_record("day", 1, "2018-11-04T12:00:00Z",
                             ["2018-11-04T03:00:00Z"], "2018-11-05T02:00:00Z")
        self.assertEqual(validate_temporal(item, "America/Sao_Paulo").from_ms, ms("2018-11-04T03:00:00Z"))

    def test_record_crossing_hour_admits_only_the_two_possible_grids(self):
        item = hours()
        item["request_started_ms"] = ms("2026-10-21T16:59:59.999Z")
        item["body_received_ms"] = ms("2026-10-21T17:00:00.001Z")
        self.assertEqual(validate_temporal(item).from_ms, ms("2026-10-21T15:00:00Z"))
        wrong = copy.deepcopy(item)
        for field in ["from", "to"]:
            wrong["answer"][field] += 3_600_000
        for bucket in wrong["answer"]["buckets"]:
            bucket["start"] += 3_600_000
        with self.assertRaises(OracleError):
            validate_temporal(wrong)

    def test_default_count_is_independent(self):
        item = hours()
        item["path"] = "/api/energy/series?step=hour"
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_count_zero_clamps_to_one(self):
        item = series_record("hour", 0, "2026-10-21T17:10:00Z", ["2026-10-21T17:00:00Z"], "2026-10-21T18:00:00Z")
        self.assertEqual(len(validate_temporal(item).starts), 1)

    def test_projection_absence_is_required_before_24_hours(self):
        item = summary("2026-10-01T10:00:00Z", projection=False)
        item["answer"]["today"] = {"from": ms("2026-09-30T22:00:00Z"), "to": ms("2026-10-01T22:00:00Z")}
        item["answer"]["yesterday"] = {"from": ms("2026-09-29T22:00:00Z"), "to": ms("2026-09-30T22:00:00Z")}
        self.assertFalse(validate_temporal(item).projection_required)

    def test_changed_expected_timezone_changes_the_calendar(self):
        with self.assertRaises(OracleError):
            validate_temporal(summary(), "UTC")

    def test_integer_clock_and_bucket_types_are_required(self):
        item = hours()
        item["answer"]["buckets"][0]["start"] = float(item["answer"]["buckets"][0]["start"])
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_history_window_comes_from_url_and_recorded_time(self):
        to = ms("2026-10-21T17:10:00Z")
        item = record("/api/history?point=fixture:x/value&hours=1&points=20", answer={"point": "fixture:x/value", "from": to - 3_600_000, "to": to})
        self.assertEqual(validate_temporal(item).from_ms, to - 3_600_000)
        item["answer"]["from"] -= 1
        with self.assertRaises(OracleError):
            validate_temporal(item)

    def test_error_status_cannot_qualify_data(self):
        item = hours()
        item["status"] = 500
        with self.assertRaises(OracleError):
            validate_temporal(item)


if __name__ == "__main__":
    unittest.main()
