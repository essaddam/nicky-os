use super::{Operation, Query};
use crate::{Bucket, HistoryError, SqlResult};
use moli_core::Value;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

const ANSWER_BYTES: usize = 1024 * 1024;

type Edges = (u64, Json, u64, Json);
pub(crate) struct Collector<'a> {
    query: &'a Query,
    bytes: usize,
    values: Vec<Vec<Json>>,
    counts: BTreeMap<(String, String), u64>,
    buckets: BTreeMap<(String, u64), Bucket>,
    edges: BTreeMap<String, Edges>,
    truncated: bool,
}
impl<'a> Collector<'a> {
    pub(crate) fn new(query: &'a Query) -> Self {
        Self {
            query,
            bytes: 0,
            values: Vec::new(),
            counts: BTreeMap::new(),
            buckets: BTreeMap::new(),
            edges: BTreeMap::new(),
            truncated: false,
        }
    }
    fn charge(&mut self, bytes: usize) -> Result<(), HistoryError> {
        self.bytes = self.bytes.saturating_add(bytes);
        if self.bytes > ANSWER_BYTES {
            return Err(HistoryError::QueryLimit);
        }
        Ok(())
    }
    pub(crate) fn push(
        &mut self,
        point: &str,
        at: u64,
        value: &Value,
    ) -> Result<bool, HistoryError> {
        if matches!(value, Value::Float(number) if !number.is_finite()) {
            return Err(HistoryError::QueryLimit);
        }
        // A code is categorical: it never merges with the integer it looks like.
        let public = match value {
            Value::EnumCode(code) => format!("enum_code:{code}").into(),
            value => value.to_json(),
        };
        match self.query.operation {
            Operation::Values => {
                if self.values.len() == self.query.max_rows {
                    self.truncated = true;
                    return Ok(false);
                }
                let row = vec![point.into(), at.into(), public];
                self.charge(
                    serde_json::to_vec(&row)
                        .map_err(|_| HistoryError::QueryLimit)?
                        .len(),
                )?;
                self.values.push(row);
            }
            Operation::Counts => {
                let key = (point.to_owned(), public.to_string());
                if !self.counts.contains_key(&key) {
                    if self.counts.len() == self.query.max_rows {
                        return Err(HistoryError::QueryLimit);
                    }
                    self.charge(key.0.len() + key.1.len() + 64)?;
                }
                *self.counts.entry(key).or_default() += 1;
            }
            Operation::NumericBuckets { width_ms } => {
                if let Some(number) = value.as_f64() {
                    self.number(point, at, number, width_ms)?;
                }
            }
            Operation::FirstLast => {
                let size = public.to_string().len();
                if let Some(previous) = self.edges.get(point) {
                    self.bytes -= previous.3.to_string().len();
                    self.charge(size)?;
                    let previous = self.edges.get_mut(point).expect("existing point");
                    previous.2 = at;
                    previous.3 = public;
                } else {
                    if self.edges.len() == self.query.max_rows {
                        return Err(HistoryError::QueryLimit);
                    }
                    self.charge(point.len() + size * 2 + 128)?;
                    self.edges
                        .insert(point.to_owned(), (at, public.clone(), at, public));
                }
            }
        }
        Ok(true)
    }
    fn number(
        &mut self,
        point: &str,
        at: u64,
        number: f64,
        width: u64,
    ) -> Result<(), HistoryError> {
        let start = self.query.from + (at - self.query.from) / width * width;
        let key = (point.to_owned(), start);
        if !self.buckets.contains_key(&key) {
            if self.buckets.len() == self.query.max_rows {
                return Err(HistoryError::QueryLimit);
            }
            self.charge(point.len() + 128)?;
            self.buckets.insert(
                key.clone(),
                Bucket {
                    ts: start,
                    avg: number,
                    min: number,
                    max: number,
                    count: 0,
                },
            );
        }
        let bucket = self.buckets.get_mut(&key).expect("existing bucket");
        bucket.count += 1;
        #[allow(clippy::cast_precision_loss)]
        {
            bucket.avg += (number - bucket.avg) / bucket.count as f64;
        }
        if !bucket.avg.is_finite() {
            return Err(HistoryError::QueryLimit);
        }
        bucket.min = bucket.min.min(number);
        bucket.max = bucket.max.max(number);
        Ok(())
    }
    pub(crate) fn finish(self) -> Result<SqlResult, HistoryError> {
        let (names, rows) = match self.query.operation {
            Operation::Values => (vec!["point", "ts", "value"], self.values),
            Operation::Counts => (
                vec!["point", "value", "count"],
                self.counts
                    .into_iter()
                    .map(|((point, value), count)| {
                        let value = serde_json::from_str(&value).expect("serialized JSON scalar");
                        vec![point.into(), value, count.into()]
                    })
                    .collect(),
            ),
            Operation::NumericBuckets { .. } => (
                vec!["point", "ts", "mean", "min", "max", "count"],
                self.buckets
                    .into_iter()
                    .map(|((point, _), bucket)| {
                        vec![
                            point.into(),
                            bucket.ts.into(),
                            json!(bucket.avg),
                            json!(bucket.min),
                            json!(bucket.max),
                            bucket.count.into(),
                        ]
                    })
                    .collect(),
            ),
            Operation::FirstLast => (
                vec!["point", "first_ts", "first", "last_ts", "last"],
                self.edges
                    .into_iter()
                    .map(|(point, (first, a, last, b))| {
                        vec![point.into(), first.into(), a, last.into(), b]
                    })
                    .collect(),
            ),
        };
        let result = SqlResult {
            columns: names.into_iter().map(str::to_owned).collect(),
            rows,
            truncated: self.truncated,
        };
        if serde_json::to_vec(&result)
            .map_err(|_| HistoryError::QueryLimit)?
            .len()
            > ANSWER_BYTES
        {
            return Err(HistoryError::QueryLimit);
        }
        Ok(result)
    }
}
