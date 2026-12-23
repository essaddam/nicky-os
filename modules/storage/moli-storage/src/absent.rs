//! Stands in for the engine in a build without it (feature `turso`): opening
//! a file says so, and nothing else can be called, since no value of these
//! types exists. Same names as the crate: the rest of the module reads alike.
use std::future::{Ready, ready};

#[derive(Debug, thiserror::Error)]
#[error("built without the recent storage engine (feature `turso`)")]
pub struct Error;
type Result<T> = std::result::Result<T, Error>;

pub trait IntoParams {}
impl<T> IntoParams for T {}

/// Dropped in a given order by their owners, like the engine's handles.
#[derive(Debug)]
enum Never {}
impl Drop for Never {
    fn drop(&mut self) {}
}

pub(crate) struct Builder(Result<Database>);
impl Builder {
    pub(crate) fn new_local(_path: &str) -> Self {
        Self(Err(Error))
    }
    pub(crate) fn build(self) -> Ready<Result<Database>> {
        ready(self.0)
    }
}

#[derive(Debug)]
pub(crate) struct Database(Never);
impl Database {
    pub(crate) fn connect(&self) -> Result<Connection> {
        match self.0 {}
    }
}

pub(crate) struct Connection(Never);
impl Connection {
    pub(crate) fn prepare_cached(&self, _sql: &str) -> Ready<Result<Statement>> {
        match self.0 {}
    }
    pub(crate) fn execute(&self, _sql: &str, _params: impl IntoParams) -> Ready<Result<u64>> {
        match self.0 {}
    }
    pub(crate) fn execute_batch(&self, _sql: &str) -> Ready<Result<()>> {
        match self.0 {}
    }
    pub(crate) fn is_autocommit(&self) -> Result<bool> {
        match self.0 {}
    }
}

pub(crate) struct Statement(Never);
impl Statement {
    pub(crate) fn execute(&mut self, _params: impl IntoParams) -> Ready<Result<u64>> {
        match self.0 {}
    }
    pub(crate) fn query(&mut self, _params: impl IntoParams) -> Ready<Result<Rows>> {
        match self.0 {}
    }
    pub(crate) fn reset(&self) -> Result<()> {
        match self.0 {}
    }
}

pub(crate) struct Rows(Never);
impl Rows {
    pub(crate) fn next(&mut self) -> Ready<Result<Option<Row>>> {
        match self.0 {}
    }
}

pub(crate) struct Row(Never);
impl Row {
    pub(crate) fn column_count(&self) -> usize {
        match self.0 {}
    }
    pub(crate) fn get_value(&self, _index: usize) -> Result<Value> {
        match self.0 {}
    }
}

#[allow(dead_code)]
pub(crate) enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}
