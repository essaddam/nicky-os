//! Match AVG's REAL-input accumulation in bundled SQLite 3.53.2.
//! `samples.num` has REAL affinity, including encoded integers and booleans.
//! Adapted from SQLite's public-domain kahanBabuskaNeumaierStep/avgFinalize.
#[derive(Default)]
pub(super) struct RealSum {
    sum: f64,
    error: f64,
}

impl RealSum {
    pub(super) fn add(&mut self, number: f64) {
        let before = self.sum;
        let next = before + number;
        self.error += if before.abs() > number.abs() {
            (before - next) + number
        } else {
            (number - next) + before
        };
        self.sum = next;
    }

    pub(super) fn value(&self) -> f64 {
        // SQLite ignores a non-finite correction after intermediate overflow.
        // This preserves its behavior; it is not a guarantee against overflow.
        if self.error.is_finite() {
            self.sum + self.error
        } else {
            self.sum
        }
    }
}
