import unittest
from storage_c2_oracle.errors import OracleError
from storage_c2_oracle.temporal import Frame, HOUR
from storage_c2_oracle.projection import projection_interval, round_amount


def frame(lo=24 * HOUR, hi=48 * HOUR):
    return Frame("summary", clock_lo=lo, clock_hi=hi,
                 periods={"month": (0, 30 * 24 * HOUR)}, projection_required=True)


class ProjectionContract(unittest.TestCase):
    def test_one_instant_can_explain_both_amounts(self):
        lo, hi = projection_interval(frame(), {"kwh": 1.0, "cost": 2.0}, {"kwh": 20.0, "cost": 40.0})
        self.assertLessEqual(lo, 36 * HOUR)
        self.assertGreaterEqual(hi, 36 * HOUR)

    def test_individually_admissible_but_incompatible_instants_are_rejected(self):
        with self.assertRaises(OracleError):
            projection_interval(frame(), {"kwh": 1.0, "cost": 2.0}, {"kwh": 30.0, "cost": 30.0})

    def test_projection_is_rounded_for_display_not_uniformly_tolerated(self):
        with self.assertRaises(OracleError):
            projection_interval(frame(), {"kwh": 1.0}, {"kwh": 20.0000000001})

    def test_unknown_projection_fields_are_rejected(self):
        with self.assertRaises(OracleError):
            projection_interval(frame(), {"kwh": 1.0}, {"kwh": 20.0, "cost": 40.0})

    def test_zero_amount_preserves_the_clock_interval(self):
        self.assertEqual(projection_interval(frame(), {"kwh": 0.0}, {"kwh": 0.0}), (24 * HOUR, 48 * HOUR))

    def test_negative_cost_uses_away_from_zero_rounding(self):
        self.assertEqual(round_amount(-1.2345), -1.235)


if __name__ == "__main__":
    unittest.main()
