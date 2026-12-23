//! Periodic input, affected balances and last receipt share one transaction.

use rusqlite::{Connection, OptionalExtension as _, TransactionBehavior, params};

use super::{EnergyError, Store, ms, unms};
use crate::periodic::{Balance, Change, Definition, Input, Receipt, Rejected, Snapshot, State};
use crate::periodic::{MAX_BALANCES, MAX_METERS};

/// No unbounded journal or in-memory replay window. Only the last input can
/// receive a duplicate acknowledgement; older replays are explicit rejections.
const MAX_STATE_BYTES: usize = 128 * 1024;

fn decode(text: &str) -> Result<State, EnergyError> {
    if text.len() > MAX_STATE_BYTES {
        return Err(Rejected::Limit.into());
    }
    serde_json::from_str(text).map_err(|e| EnergyError::Internal(format!("periodic state: {e}")))
}

pub(super) fn load(
    conn: &Connection,
    definition: &Definition,
) -> Result<Option<State>, EnergyError> {
    let text: Option<String> = conn
        .query_row(
            "SELECT state FROM periodic_state WHERE meter = ?1",
            [&definition.id],
            |row| row.get(0),
        )
        .optional()?;
    let state = text.as_deref().map(decode).transpose()?;
    if state.as_ref().is_some_and(|s| s.definition != *definition) {
        return Err(Rejected::DefinitionChanged.into());
    }
    Ok(state)
}

pub(super) fn balance(
    conn: &Connection,
    definition: &Definition,
    cycle: u64,
    tariff: &str,
) -> Result<Option<Balance>, EnergyError> {
    Ok(conn
        .query_row(
            "SELECT consumed, correction, cost, estimated FROM periodic_balance
         WHERE meter = ?1 AND cycle = ?2 AND tariff = ?3",
            params![definition.id, ms(cycle), tariff],
            |row| {
                Ok(Balance {
                    cycle_start: cycle,
                    tariff: (!tariff.is_empty()).then(|| tariff.to_owned()),
                    consumed_kwh: row.get(0)?,
                    correction_kwh: row.get(1)?,
                    cost: row.get(2)?,
                    allocation_estimated: row.get(3)?,
                    basis: definition.basis,
                })
            },
        )
        .optional()?)
}

fn add(
    conn: &Connection,
    definition: &Definition,
    change: &Balance,
    correction: bool,
) -> Result<(), EnergyError> {
    let tariff = change.tariff.as_deref().unwrap_or("");
    let previous = balance(conn, definition, change.cycle_start, tariff)?;
    if correction && previous.is_none() {
        return Err(Rejected::UnknownBalance.into());
    }
    let mut total = change.clone();
    if let Some(previous) = previous {
        total.consumed_kwh += previous.consumed_kwh;
        total.correction_kwh += previous.correction_kwh;
        total.cost = total.cost.zip(previous.cost).map(|(a, b)| a + b);
        total.allocation_estimated |= previous.allocation_estimated;
    }
    if !total.consumed_kwh.is_finite()
        || total.consumed_kwh < 0.0
        || !total.correction_kwh.is_finite()
        || !(total.consumed_kwh + total.correction_kwh).is_finite()
        || total.cost.is_some_and(|c| !c.is_finite())
    {
        return Err(Rejected::InvalidInput.into());
    }
    conn.execute(
        "INSERT INTO periodic_balance (meter, cycle, tariff, consumed, correction, cost, estimated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (meter, cycle, tariff) DO UPDATE SET consumed = excluded.consumed,
         correction = excluded.correction, cost = excluded.cost, estimated = excluded.estimated",
        params![
            definition.id,
            ms(total.cycle_start),
            tariff,
            total.consumed_kwh,
            total.correction_kwh,
            total.cost,
            total.allocation_estimated
        ],
    )?;
    Ok(())
}

/// Borrowed transaction connection: callers own durability and commit.
pub(super) fn apply(
    conn: &Connection,
    definition: &Definition,
    input: &Input,
) -> Result<Receipt, EnergyError> {
    let tz = definition.zone()?;
    input.check()?;
    let mut state = if let Some(state) = load(conn, definition)? {
        state
    } else {
        let count = super::periodic_source::count(conn)?;
        if count >= i64::try_from(MAX_METERS).map_err(|_| Rejected::Limit)?
            && !super::periodic_source::owned(conn, &definition.id)?
        {
            return Err(Rejected::Limit.into());
        }
        State::new(definition, input, &tz)?
    };
    if input.sequence == state.snapshot.sequence {
        if state.last != *input {
            return Err(Rejected::SequenceConflict.into());
        }
        return Ok(Receipt {
            duplicate: true,
            state: state.snapshot,
        });
    }
    let changes = state.apply(input, &tz)?;
    for change in changes {
        add(
            conn,
            definition,
            &change,
            matches!(input.change, Change::Correction { .. }),
        )?;
    }
    let encoded = serde_json::to_string(&state)
        .map_err(|e| EnergyError::Internal(format!("periodic state: {e}")))?;
    if encoded.len() > MAX_STATE_BYTES {
        return Err(Rejected::Limit.into());
    }
    conn.execute(
        "INSERT INTO periodic_state (meter, state) VALUES (?1, ?2)
     ON CONFLICT (meter) DO UPDATE SET state = excluded.state",
        params![definition.id, encoded],
    )?;
    Ok(Receipt {
        duplicate: false,
        state: state.snapshot,
    })
}

impl Store {
    pub(crate) fn periodic_apply(
        &self,
        definition: &Definition,
        input: &Input,
    ) -> Result<Receipt, EnergyError> {
        definition.zone()?;
        input.check()?;
        let mut conn = self.sqlite()?.conn();
        // Hold the connection lock through durability and policy restoration.
        // A periodic commit uses FULL without changing legacy write policy.
        let previous: i64 = conn.pragma_query_value(None, "synchronous", |r| r.get(0))?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        let result: Result<Receipt, EnergyError> = (|| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if super::periodic_source::owned(&tx, &definition.id)? {
                return Err(Rejected::DefinitionChanged.into());
            }
            let receipt = apply(&tx, definition, input)?;
            tx.commit()?;
            Ok(receipt)
        })();
        // The transaction has been committed or dropped before the PRAGMA.
        // If restoration fails after commit, return uncertainty, never success;
        // retrying the same input can recover its already durable receipt.
        let restored = conn
            .pragma_update(None, "synchronous", previous)
            .map_err(EnergyError::from);
        match (result, restored) {
            (Ok(receipt), Ok(())) => Ok(receipt),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }

    pub(crate) fn periodic_state(
        &self,
        definition: &Definition,
    ) -> Result<Option<Snapshot>, EnergyError> {
        definition.zone()?;
        load(&self.sqlite()?.conn(), definition).map(|state| state.map(|s| s.snapshot))
    }

    pub(crate) fn periodic_balances(
        &self,
        definition: &Definition,
        from: u64,
        to: u64,
    ) -> Result<Vec<Balance>, EnergyError> {
        definition.zone()?;
        if from >= to || to > i64::MAX as u64 {
            return Err(Rejected::InvalidInput.into());
        }
        let conn = self.sqlite()?.conn();
        // Also verify provenance and immutable configuration on reads.
        if load(&conn, definition)?.is_none() {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(
            "SELECT cycle, tariff, consumed, correction, cost, estimated
             FROM periodic_balance WHERE meter = ?1 AND cycle >= ?2 AND cycle < ?3
             ORDER BY cycle, tariff LIMIT ?4",
        )?;
        let limit = i64::try_from(MAX_BALANCES + 1).map_err(|_| Rejected::Limit)?;
        let result = stmt
            .query_map(params![definition.id, ms(from), ms(to), limit], |row| {
                let tariff: String = row.get(1)?;
                Ok(Balance {
                    cycle_start: unms(row.get(0)?),
                    tariff: (!tariff.is_empty()).then_some(tariff),
                    consumed_kwh: row.get(2)?,
                    correction_kwh: row.get(3)?,
                    cost: row.get(4)?,
                    allocation_estimated: row.get(5)?,
                    basis: definition.basis,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if result.len() > MAX_BALANCES {
            return Err(Rejected::Limit.into());
        }
        Ok(result)
    }
}
