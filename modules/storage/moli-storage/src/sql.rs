//! Internal connection boundary shared by the history and energy stores.

use std::fmt;

use rusqlite::types::{FromSql, ValueRef};

#[cfg(not(feature = "turso"))]
use crate::turso;
use crate::{
    StorageError,
    executor::{Executor, run},
};

pub struct Connection {
    pub(crate) inner: turso::Connection,
    // A connection may outlive the HotStore that created it.
    pub(crate) lease: std::sync::Arc<std::fs::File>,
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection").finish_non_exhaustive()
    }
}

pub struct Row {
    inner: turso::Row,
}
impl fmt::Debug for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Row").finish_non_exhaustive()
    }
}

impl Connection {
    pub(crate) fn new(inner: turso::Connection, lease: std::sync::Arc<std::fs::File>) -> Self {
        Self { inner, lease }
    }

    pub fn execute(
        &self,
        sql: &str,
        params: impl turso::IntoParams,
    ) -> Result<usize, StorageError> {
        let mut statement = run(self.inner.prepare_cached(sql))?;
        let result = run(statement.execute(params))
            .map_err(StorageError::from)
            .and_then(|count| {
                usize::try_from(count)
                    .map_err(|_| StorageError::Invalid("database change count overflow".into()))
            });
        let reset = statement.reset().map_err(StorageError::from);
        match result {
            Err(error) => Err(error),
            Ok(count) => reset.map(|()| count),
        }
    }

    pub fn execute_batch(&self, sql: &str) -> Result<(), StorageError> {
        Ok(run(self.inner.execute_batch(sql))?)
    }

    pub fn is_autocommit(&self) -> Result<bool, StorageError> {
        Ok(self.inner.is_autocommit()?)
    }

    pub fn query_many<T>(
        &self,
        sql: &str,
        params: impl turso::IntoParams,
        mut read: impl FnMut(&Row) -> Result<T, StorageError>,
    ) -> Result<Vec<T>, StorageError> {
        let mut values = Vec::new();
        self.query_each(sql, params, |row| {
            values.push(read(row)?);
            Ok(())
        })?;
        Ok(values)
    }

    pub fn query_each(
        &self,
        sql: &str,
        params: impl turso::IntoParams,
        mut read: impl FnMut(&Row) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        self.query_while(sql, params, |row| {
            read(row)?;
            Ok(true)
        })
    }

    pub fn query_while(
        &self,
        sql: &str,
        params: impl turso::IntoParams,
        mut read: impl FnMut(&Row) -> Result<bool, StorageError>,
    ) -> Result<(), StorageError> {
        let executor = Executor::default();
        let mut statement = executor.run(self.inner.prepare_cached(sql))?;
        let mut rows = executor.run(statement.query(params))?;
        let result = (|| {
            while let Some(row) = executor.run(rows.next())? {
                if !read(&Row { inner: row })? {
                    break;
                }
            }
            Ok(())
        })();
        drop(rows);
        let reset = statement.reset().map_err(StorageError::from);
        match result {
            Err(error) => Err(error),
            Ok(()) => reset,
        }
    }

    pub fn transaction(&mut self) -> Result<Transaction<'_>, StorageError> {
        self.execute_batch("BEGIN IMMEDIATE")?;
        Ok(Transaction {
            connection: self,
            committed: false,
        })
    }

    pub fn read_transaction(&mut self) -> Result<Transaction<'_>, StorageError> {
        self.execute_batch("BEGIN")?;
        Ok(Transaction {
            connection: self,
            committed: false,
        })
    }

    pub fn query_row<T>(
        &self,
        sql: &str,
        params: impl turso::IntoParams,
        read: impl FnOnce(&Row) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let mut statement = run(self.inner.prepare_cached(sql))?;
        let mut rows = run(statement.query(params))?;
        let result = run(rows.next())
            .map_err(StorageError::from)
            .and_then(|row| row.ok_or(StorageError::NoRows))
            .map(|row| Row { inner: row })
            .and_then(|row| read(&row));
        drop(rows);
        // A cached statement must not keep a read cursor across a later write.
        let reset = statement.reset().map_err(StorageError::from);
        match result {
            Err(error) => Err(error),
            Ok(value) => reset.map(|()| value),
        }
    }
}

/// Rollback completes before the writer is released, including on early return.
#[derive(Debug)]
pub struct Transaction<'a> {
    connection: &'a Connection,
    committed: bool,
}

impl Transaction<'_> {
    pub fn commit(mut self) -> Result<(), StorageError> {
        self.connection.execute_batch("COMMIT")?;
        self.committed = true;
        Ok(())
    }
}

impl std::ops::Deref for Transaction<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.connection
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let _ = self.connection.execute_batch("ROLLBACK");
        }
    }
}

impl Row {
    pub fn get<I, T>(&self, index: I) -> Result<T, StorageError>
    where
        I: TryInto<usize>,
        T: FromSql,
    {
        let index = index
            .try_into()
            .map_err(|_| StorageError::Invalid("invalid column index".into()))?;
        if index >= self.inner.column_count() {
            return Err(StorageError::Invalid("column outside result".into()));
        }
        let owned = self.inner.get_value(index)?;
        let value = match &owned {
            turso::Value::Null => ValueRef::Null,
            turso::Value::Integer(n) => ValueRef::Integer(*n),
            turso::Value::Real(n) => ValueRef::Real(*n),
            turso::Value::Text(s) => ValueRef::Text(s.as_bytes()),
            turso::Value::Blob(b) => ValueRef::Blob(b),
        };
        T::column_result(value).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(index, value.data_type(), Box::new(error))
                .into()
        })
    }
}
