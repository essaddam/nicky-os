//! Closed, bounded history questions; no caller-supplied SQL reaches the database.
pub(crate) mod collect;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Selector {
    Point(String),
    /// `*` matches any run of characters, as in the history retention configuration.
    Pattern(String),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Values,
    NumericBuckets { width_ms: u64 },
    Counts,
    FirstLast,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub selector: Selector,
    pub from: u64,
    pub to: u64,
    pub operation: Operation,
    #[serde(default = "default_rows")]
    pub max_rows: usize,
}

const fn default_rows() -> usize {
    200
}

impl Query {
    pub(crate) fn validate(&self) -> Result<(), crate::HistoryError> {
        let text = match &self.selector {
            Selector::Point(text) | Selector::Pattern(text) => text,
        };
        if text.is_empty()
            || text.len() > 256
            || text.chars().any(char::is_control)
            || self.from > self.to
            || self.to >= 1_u64 << 44
            || self.max_rows == 0
            || self.max_rows > 200
            || matches!(self.operation, Operation::NumericBuckets { width_ms: 0 })
        {
            return Err(crate::HistoryError::QueryInvalid);
        }
        Ok(())
    }
}
