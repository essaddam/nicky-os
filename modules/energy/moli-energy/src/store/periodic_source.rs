//! Source enrollment and ingestion share the periodic reducer's transaction.
use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension as _, TransactionBehavior, params};

use super::{EnergyError, Store, periodic};
use crate::meter::Reading;
use crate::periodic::{
    Balance, Change, Definition, Input, MAX_FRAGMENTS, MAX_METERS, Rejected, Source, State, Tariff,
};
#[cfg(test)]
use crate::periodic_source::Descriptor;
use crate::periodic_source::{
    CONFIGURED_TARIFF, CaptureFence, Checkpoint, Declaration, Observation, PeriodicInfo,
    PriceRequest, Pricing, Window, same_index, step,
};
use crate::report;

mod operations;

const ADJUSTED: i64 = 1;
const PARTIAL: i64 = 2;

#[derive(Clone, Debug)]
struct OwnedBalance {
    balance: Balance,
    quality: i64,
}
impl std::ops::Deref for OwnedBalance {
    type Target = Balance;
    fn deref(&self) -> &Balance {
        &self.balance
    }
}

struct Totals {
    consumed: f64,
    correction: f64,
    net: f64,
    known_cost: f64,
}
fn totals(rows: &[OwnedBalance]) -> Result<Totals, EnergyError> {
    let consumed: f64 = rows.iter().map(|r| r.consumed_kwh).sum();
    let correction: f64 = rows.iter().map(|r| r.correction_kwh).sum();
    let net = consumed + correction;
    if !consumed.is_finite()
        || consumed < 0.0
        || !correction.is_finite()
        || !net.is_finite()
        || net < 0.0
    {
        return Err(Rejected::InvalidInput.into());
    }
    Ok(Totals {
        consumed,
        correction,
        net,
        known_cost: rows.iter().filter_map(|r| r.cost).sum(),
    })
}

const MAX_CHECKPOINT_BYTES: usize = 8192;
const MAX_REDUCER_BYTES: usize = 128 * 1024;

pub(super) fn owned(conn: &Connection, id: &str) -> Result<bool, EnergyError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM periodic_source WHERE meter=?1)",
        [id],
        |r| r.get(0),
    )?)
}
pub(super) fn count(conn: &Connection) -> Result<i64, EnergyError> {
    Ok(conn.query_row("SELECT count(*) FROM (SELECT meter FROM periodic_state UNION SELECT meter FROM periodic_source)", [], |r| r.get(0))?)
}
fn load(conn: &Connection, id: &str) -> Result<Option<Checkpoint>, EnergyError> {
    let text: Option<String> = conn
        .query_row(
            "SELECT checkpoint FROM periodic_source WHERE meter=?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    text.map(|text| {
        if text.len() > MAX_CHECKPOINT_BYTES {
            return Err(Rejected::Limit.into());
        }
        let checkpoint: Checkpoint = serde_json::from_str(&text)
            .map_err(|_| EnergyError::Invalid("periodic.invalid_checkpoint".into()))?;
        if !checkpoint.valid() || checkpoint.declaration.definition.id != id {
            return Err(EnergyError::Invalid("periodic.invalid_checkpoint".into()));
        }
        Ok(checkpoint)
    })
    .transpose()
}
fn save(conn: &Connection, checkpoint: &Checkpoint) -> Result<(), EnergyError> {
    let encoded =
        serde_json::to_string(checkpoint).map_err(|e| EnergyError::Internal(e.to_string()))?;
    if encoded.len() > MAX_CHECKPOINT_BYTES {
        return Err(Rejected::Limit.into());
    }
    conn.execute("INSERT INTO periodic_source(meter,checkpoint) VALUES(?1,?2) ON CONFLICT(meter) DO UPDATE SET checkpoint=excluded.checkpoint",
        params![checkpoint.declaration.definition.id, encoded])?;
    Ok(())
}
fn enrolled(
    conn: &Connection,
    declaration: &Declaration,
    now: u64,
) -> Result<Checkpoint, EnergyError> {
    if let Some(checkpoint) = load(conn, &declaration.definition.id)? {
        return Ok(checkpoint);
    }
    // Never adopt a standalone library identity without its source checkpoint.
    if periodic::load(conn, &declaration.definition)?.is_some() {
        return Err(Rejected::DefinitionChanged.into());
    }
    if count(conn)? >= i64::try_from(MAX_METERS).map_err(|_| Rejected::Limit)? {
        return Err(Rejected::Limit.into());
    }
    let checkpoint = Checkpoint::new(declaration.clone(), now);
    save(conn, &checkpoint)?;
    Ok(checkpoint)
}

fn physical(balance: &Balance) -> bool {
    balance.consumed_kwh.is_finite()
        && balance.consumed_kwh >= 0.0
        && balance.correction_kwh.is_finite()
        && same_index(balance.correction_kwh, 0.0)
        && (balance.consumed_kwh + balance.correction_kwh).is_finite()
}

fn adjusted_physical(balance: &Balance) -> bool {
    balance.consumed_kwh.is_finite()
        && balance.consumed_kwh >= 0.0
        && balance.correction_kwh.is_finite()
        && (balance.consumed_kwh + balance.correction_kwh).is_finite()
        && balance.consumed_kwh + balance.correction_kwh >= 0.0
}

fn stored_cost(balance: &OwnedBalance) -> bool {
    if balance.tariff.is_some() {
        balance
            .cost
            .map_or(balance.quality & ADJUSTED != 0, |cost| {
                cost.is_finite() && cost >= 0.0
            })
    } else {
        balance.cost.is_none_or(|cost| same_index(cost, 0.0))
    }
}

/// None means an invalid owned partition, distinct from an absent balance and
/// from SQL failure. Never hide foreign rows behind a tariff-name predicate.
fn compartments(
    conn: &Connection,
    definition: &Definition,
    cycle: u64,
) -> Result<Option<Vec<OwnedBalance>>, EnergyError> {
    let extended = load(conn, &definition.id)?.is_some_and(|c| c.operations.is_some());
    let mut stmt = conn.prepare(
        "SELECT CASE WHEN length(CAST(tariff AS BLOB))<=64 THEN tariff ELSE '!' END,
                consumed,correction,cost,estimated,quality FROM periodic_balance
         WHERE meter=?1 AND cycle=?2 ORDER BY tariff LIMIT 3",
    )?;
    let rows = stmt
        .query_map(
            params![
                definition.id,
                i64::try_from(cycle).map_err(|_| Rejected::InvalidInput)?
            ],
            |row| {
                let name: String = row.get(0)?;
                Ok(OwnedBalance {
                    balance: Balance {
                        cycle_start: cycle,
                        tariff: (!name.is_empty()).then_some(name),
                        consumed_kwh: row.get(1)?,
                        correction_kwh: row.get(2)?,
                        cost: row.get(3)?,
                        allocation_estimated: row.get(4)?,
                        basis: definition.basis,
                    },
                    quality: row.get(5)?,
                })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    if rows.len() > 2
        || rows.iter().any(|b| {
            !(0..=3).contains(&b.quality)
                || (b.quality != 0 && !extended)
                || (if b.quality & ADJUSTED == 0 {
                    !physical(b)
                } else {
                    !adjusted_physical(b)
                })
                || b.tariff
                    .as_deref()
                    .is_some_and(|name| name != CONFIGURED_TARIFF)
        })
    {
        return Ok(None);
    }
    Ok(Some(rows))
}

fn pricing_matches(checkpoint: &Checkpoint, state: Option<&State>) -> Result<(), EnergyError> {
    let expected = checkpoint
        .pricing
        .as_ref()
        .map_or_else(Tariff::default, Pricing::tariff);
    let has_state = match checkpoint.declaration.definition.source {
        Source::Cumulative => checkpoint.first_anchor.is_some(),
        Source::Delta => checkpoint
            .operations
            .as_ref()
            .is_some_and(|o| o.delivery.is_some()),
    };
    let invalid_receipt = checkpoint.operations.as_ref().is_some_and(|o| {
        [o.delivery.as_ref(), o.control.as_ref()]
            .into_iter()
            .flatten()
            .any(|r| state.is_none_or(|s| r.receipt.state.sequence > s.snapshot.sequence))
    });
    if state.is_some() != has_state
        || invalid_receipt
        || state.is_some_and(|s| {
            s.snapshot.tariff != expected
                || checkpoint
                    .pricing
                    .as_ref()
                    .and_then(|p| p.applied_at)
                    .is_some_and(|at| at > s.snapshot.ts)
        })
    {
        return Err(Rejected::InvalidInput.into());
    }
    Ok(())
}

fn sync_pricing(
    checkpoint: &mut Checkpoint,
    state: Option<&State>,
    desired: PriceRequest,
    now: u64,
) -> Result<(), EnergyError> {
    if i64::try_from(now).is_err() {
        return Err(Rejected::InvalidInput.into());
    }
    let snapshot_at = state.map(|s| s.snapshot.ts);
    let now = now.max(checkpoint.activated_at);
    if let Some(pricing) = checkpoint.pricing.as_mut() {
        pricing.sync(desired, now, snapshot_at);
    } else {
        checkpoint.pricing = Some(Pricing::new(desired, now.max(snapshot_at.unwrap_or(0))));
    }
    if !checkpoint.valid() {
        return Err(Rejected::InvalidInput.into());
    }
    Ok(())
}

struct SamplePlan {
    state: State,
    inputs: Vec<Input>,
    changes: Vec<Balance>,
    pricing: Option<Pricing>,
}
impl SamplePlan {
    fn append(
        &mut self,
        ts: u64,
        change: Change,
        tz: &jiff::tz::TimeZone,
    ) -> Result<(), EnergyError> {
        let input = Input {
            sequence: self
                .state
                .snapshot
                .sequence
                .checked_add(1)
                .ok_or(Rejected::Limit)?,
            ts,
            change,
        };
        input.check()?;
        let changes = self.state.apply(&input, tz)?;
        if self.changes.len() + changes.len() > MAX_FRAGMENTS
            || serde_json::to_vec(&self.state)
                .map_err(|e| EnergyError::Internal(e.to_string()))?
                .len()
                > MAX_REDUCER_BYTES
        {
            return Err(Rejected::Limit.into());
        }
        self.changes.extend(changes);
        self.inputs.push(input);
        Ok(())
    }
}

fn sample_plan(
    checkpoint: &Checkpoint,
    durable: Option<&State>,
    sample: Reading,
    force_unknown: bool,
) -> Result<SamplePlan, EnergyError> {
    let definition = &checkpoint.declaration.definition;
    let tz = definition.zone()?;
    let state = if let Some(state) = durable {
        state.clone()
    } else {
        State::new(
            definition,
            &Input {
                sequence: 1,
                ts: sample.ts,
                change: Change::Sample { kwh: sample.kwh },
            },
            &tz,
        )?
    };
    let mut plan = SamplePlan {
        state,
        inputs: Vec::with_capacity(3),
        changes: Vec::new(),
        pricing: checkpoint.pricing.clone(),
    };
    let bridge = plan.pricing.as_ref().is_some_and(|p| p.bridge_unknown);
    if (bridge || force_unknown) && plan.state.snapshot.tariff != Tariff::default() {
        // Only the durable reducer timestamp, never the older Tracker anchor.
        let at = plan.state.snapshot.ts;
        plan.append(at, Change::Tariff(Tariff::default()), &tz)?;
        let pricing = plan.pricing.as_mut().ok_or(Rejected::InvalidInput)?;
        pricing.applied = None;
        pricing.applied_at = Some(at);
    }
    plan.append(sample.ts, Change::Sample { kwh: sample.kwh }, &tz)?;
    if force_unknown {
        let pricing = plan.pricing.as_mut().ok_or(Rejected::InvalidInput)?;
        pricing.overflow = true;
        pricing.applied = None;
    }
    if plan
        .pricing
        .as_ref()
        .is_some_and(|p| p.bridge_unknown && p.armed_at.is_some_and(|at| sample.ts > at))
    {
        let price = {
            let pricing = plan.pricing.as_mut().ok_or(Rejected::InvalidInput)?;
            pricing.bridge_unknown = false;
            pricing.eligible_price()
        };
        if let Some(price) = price {
            plan.append(
                sample.ts,
                Change::Tariff(Tariff {
                    name: Some(CONFIGURED_TARIFF.into()),
                    price_per_kwh: Some(price),
                }),
                &tz,
            )?;
            let pricing = plan.pricing.as_mut().ok_or(Rejected::InvalidInput)?;
            pricing.applied = Some(price);
            pricing.applied_at = Some(sample.ts);
        }
    }
    Ok(plan)
}

/// Run the real reducer first. Only newly produced monetary arithmetic can
/// select the unknown-price branch. Every SQL/limit/physical error propagates.
fn monetary_overflow(
    conn: &Connection,
    definition: &Definition,
    plan: &SamplePlan,
) -> Result<bool, EnergyError> {
    let mut cycles: BTreeMap<u64, Vec<OwnedBalance>> = BTreeMap::new();
    let mut overflow = false;
    for change in &plan.changes {
        if !physical(change)
            || change
                .tariff
                .as_deref()
                .is_some_and(|name| name != CONFIGURED_TARIFF)
        {
            return Err(Rejected::InvalidInput.into());
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = cycles.entry(change.cycle_start)
        {
            let rows = compartments(conn, definition, change.cycle_start)?
                .ok_or(Rejected::InvalidInput)?;
            if rows.iter().any(|row| !stored_cost(row))
                || !totals(&rows)?.known_cost.is_finite()
                || rows.iter().any(|row| row.tariff.is_some())
                    && plan
                        .pricing
                        .as_ref()
                        .is_none_or(|p| p.registry_currency.is_none())
            {
                return Err(Rejected::InvalidInput.into());
            }
            entry.insert(rows);
        }
        let rows = cycles
            .get_mut(&change.cycle_start)
            .ok_or(Rejected::InvalidInput)?;
        let previous = rows.iter().position(|b| b.tariff == change.tariff);
        let quality = previous.map_or(0, |i| rows[i].quality);
        let mut total = change.clone();
        if let Some(index) = previous {
            let was = &rows[index];
            total.consumed_kwh += was.consumed_kwh;
            total.correction_kwh += was.correction_kwh;
            total.cost = total.cost.zip(was.cost).map(|(a, b)| a + b);
            total.allocation_estimated |= was.allocation_estimated;
        }
        // Physical arithmetic is classified before any monetary outcome.
        if !adjusted_physical(&total) {
            return Err(Rejected::InvalidInput.into());
        }
        if change.tariff.is_some()
            && (change.cost.is_none() || (total.cost.is_none() && quality & ADJUSTED == 0))
        {
            return Err(Rejected::InvalidInput.into());
        }
        overflow |= change.cost.is_some_and(|v| !v.is_finite())
            || total.cost.is_some_and(|v| !v.is_finite());
        if change.cost.is_some_and(|v| v < 0.0) || total.cost.is_some_and(|v| v < 0.0) {
            return Err(Rejected::InvalidInput.into());
        }
        if let Some(index) = previous {
            rows[index].balance = total;
        } else {
            rows.push(OwnedBalance {
                balance: total,
                quality: 0,
            });
        }
        overflow |= !totals(rows)?.known_cost.is_finite();
        if rows.len() > 2 || cycles.len() > MAX_FRAGMENTS {
            return Err(Rejected::Limit.into());
        }
    }
    Ok(overflow)
}

fn source_window(
    conn: &Connection,
    checkpoint: &Checkpoint,
    from: u64,
    to: u64,
) -> Result<Window, EnergyError> {
    let mut window = Window {
        from,
        to,
        kwh: None,
        consumed_kwh: None,
        correction_kwh: None,
        adjusted: false,
        cost: None,
        cost_status: "absent",
        partial: checkpoint.first_anchor.is_none_or(|a| a >= from),
        allocation_estimated: false,
    };
    let Some(rows) = compartments(conn, &checkpoint.declaration.definition, from)? else {
        window.cost_status = "invalid";
        return Ok(window);
    };
    let gap = checkpoint.operations.as_ref().and_then(|o| o.gap_since);
    window.partial |= gap.is_some_and(|at| at < to);
    if rows.is_empty() {
        window.partial |= checkpoint.declaration.definition.source == Source::Delta;
        return Ok(window);
    }
    let Ok(sum) = totals(&rows) else {
        window.cost_status = "invalid";
        return Ok(window);
    };
    window.kwh = Some(sum.net);
    window.consumed_kwh = Some(sum.consumed);
    window.correction_kwh = Some(sum.correction);
    window.adjusted = rows.iter().any(|r| r.quality & ADJUSTED != 0);
    window.partial |= rows.iter().any(|r| r.quality & PARTIAL != 0);
    window.allocation_estimated = rows.iter().any(|b| b.allocation_estimated);
    if rows.iter().any(|b| !stored_cost(b))
        || !sum.known_cost.is_finite()
        || rows.iter().any(|b| b.tariff.is_some())
            && checkpoint
                .pricing
                .as_ref()
                .is_none_or(|p| p.registry_currency.is_none())
    {
        window.cost_status = "invalid";
    } else if rows.iter().any(|b| b.tariff.is_none() || b.cost.is_none()) {
        // Includes an old unknown-price delta-zero line with Some(0).
        window.cost_status = "unknown";
    } else {
        let cost = sum.known_cost;
        if cost.is_finite() {
            window.cost = Some(cost);
            window.cost_status = "known";
        } else {
            window.cost_status = "invalid";
        }
    }
    Ok(window)
}

impl Store {
    /// FULL, BEGIN, read/modify/write, COMMIT, restore policy, under one lock.
    /// Errors after COMMIT may still have durable effects; EVERY operation reads
    /// its checkpoint again. No ingestion RAM can be accidentally replayed.
    fn source_transaction<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, EnergyError>,
    ) -> Result<T, EnergyError> {
        let mut conn = self.sqlite()?.conn();
        let previous: i64 = conn.pragma_query_value(None, "synchronous", |r| r.get(0))?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        let result = (|| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = f(&tx)?;
            tx.commit()?;
            Ok(value)
        })();
        let restored = conn
            .pragma_update(None, "synchronous", previous)
            .map_err(EnergyError::from);
        match (result, restored) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }
    pub(crate) fn source_status(&self, id: &str, status: &str) {
        let mut errors = self
            .source_errors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if errors.contains_key(id) || errors.len() < MAX_METERS {
            errors.insert(id.into(), status.into());
        }
    }
    #[cfg(test)]
    pub(crate) fn source_activate(
        &self,
        declaration: &Declaration,
        now: u64,
    ) -> Result<(), EnergyError> {
        self.source_transaction(|conn| {
            let mut checkpoint = enrolled(conn, declaration, now)?;
            if checkpoint.declaration != *declaration {
                checkpoint.halted = true;
                save(conn, &checkpoint)?;
            }
            Ok(())
        })
    }
    /// Synchronize one durable price intention without putting a wall-clock
    /// tariff Input ahead of a source sample still in transit.
    pub(crate) fn source_activate_pricing(
        &self,
        declaration: &Declaration,
        price: Option<f64>,
        currency: &str,
        now: u64,
    ) -> Result<(), EnergyError> {
        let desired = PriceRequest::new(price, currency)?;
        if i64::try_from(now).is_err() {
            return Err(Rejected::InvalidInput.into());
        }
        self.source_transaction(|conn| {
            let mut checkpoint = enrolled(conn, declaration, now)?;
            if checkpoint.declaration != *declaration {
                checkpoint.halted = true;
                return save(conn, &checkpoint);
            }
            let state = periodic::load(conn, &declaration.definition)?;
            pricing_matches(&checkpoint, state.as_ref())?;
            let before = checkpoint.clone();
            sync_pricing(&mut checkpoint, state.as_ref(), desired, now)?;
            if checkpoint != before {
                save(conn, &checkpoint)?;
            }
            Ok(())
        })
    }
    #[cfg(test)]
    pub(crate) fn source_update(
        &self,
        declaration: &Declaration,
        descriptor: Result<Descriptor, &'static str>,
        sample: Option<Reading>,
        now: u64,
    ) -> Result<&'static str, EnergyError> {
        self.source_ingest(
            declaration,
            Observation {
                descriptor,
                available: sample.is_some(),
                sample,
            },
            None,
            None,
            now,
        )
    }
    /// Snapshot all control revisions before the shared Hub capture. A refused
    /// checkpoint stays local to its ID; shared admission/schema failure is
    /// distinct. Release the connection before DeviceView or any await.
    pub(crate) fn source_capture_fences_by_id(
        &self,
        declarations: &[Declaration],
    ) -> Result<Vec<Result<CaptureFence, EnergyError>>, EnergyError> {
        if declarations.len() > MAX_METERS {
            return Err(Rejected::Limit.into());
        }
        let conn = self.sqlite()?.conn();
        // A missing/unreadable shared schema can fail the whole capture. An
        // individual row's version, size or decoding error must not do so.
        drop(conn.prepare("SELECT checkpoint FROM periodic_source WHERE meter=?1")?);
        Ok(declarations
            .iter()
            .map(|declaration| {
                load(&conn, &declaration.definition.id).map(|checkpoint| CaptureFence {
                    id: declaration.definition.id.clone(),
                    revision: checkpoint
                        .as_ref()
                        .and_then(|c| c.operations.as_ref())
                        .map_or(0, |o| o.revision),
                })
            })
            .collect())
    }

    // Keep the original single-source F1 oracles unchanged. The production
    // fanout consumes each result separately through the by-ID entry above.
    #[cfg(test)]
    pub(crate) fn source_capture_fences(
        &self,
        declarations: &[Declaration],
    ) -> Result<Vec<CaptureFence>, EnergyError> {
        self.source_capture_fences_by_id(declarations)?
            .into_iter()
            .collect()
    }

    pub(crate) fn source_update_captured(
        &self,
        declaration: &Declaration,
        observation: Observation,
        pricing: PriceRequest,
        fence: &CaptureFence,
        now: u64,
    ) -> Result<&'static str, EnergyError> {
        self.source_ingest(declaration, observation, Some(pricing), Some(fence), now)
    }

    #[cfg(test)]
    pub(crate) fn source_update_pricing(
        &self,
        declaration: &Declaration,
        descriptor: Result<Descriptor, &'static str>,
        sample: Option<Reading>,
        pricing: PriceRequest,
        now: u64,
    ) -> Result<&'static str, EnergyError> {
        self.source_ingest(
            declaration,
            Observation {
                descriptor,
                available: sample.is_some(),
                sample,
            },
            Some(pricing),
            None,
            now,
        )
    }
    fn source_ingest(
        &self,
        declaration: &Declaration,
        observation: Observation,
        pricing: Option<PriceRequest>,
        fence: Option<&CaptureFence>,
        now: u64,
    ) -> Result<&'static str, EnergyError> {
        let Observation {
            descriptor, sample, ..
        } = observation;
        self.source_transaction(|conn| {
            if let Some(fence) = fence {
                let checkpoint = load(conn, &declaration.definition.id)?;
                let revision = checkpoint
                    .as_ref()
                    .and_then(|c| c.operations.as_ref())
                    .map_or(0, |o| o.revision);
                if fence.id != declaration.definition.id || fence.revision != revision {
                    // No enrollment, pricing sync, descriptor halt or sample
                    // mutation from an observation taken before this control.
                    return Ok("stale_capture");
                }
            }
            let mut checkpoint = enrolled(conn, declaration, now)?;
            if checkpoint.declaration != *declaration {
                checkpoint.halted = true;
                save(conn, &checkpoint)?;
                return Ok("binding_changed");
            }
            if checkpoint.halted {
                return Ok("discontinuity");
            }
            let state = periodic::load(conn, &declaration.definition)?;
            pricing_matches(&checkpoint, state.as_ref())?;
            if let Some(pricing) = pricing {
                let before = checkpoint.clone();
                sync_pricing(&mut checkpoint, state.as_ref(), pricing, now)?;
                if checkpoint != before {
                    save(conn, &checkpoint)?;
                }
            }
            let descriptor = match descriptor {
                Ok(descriptor) => descriptor,
                Err("missing") => return Ok("missing"),
                Err(_) => {
                    if checkpoint.descriptor.is_some() {
                        checkpoint.halted = true;
                        save(conn, &checkpoint)?;
                        return Ok("discontinuity");
                    }
                    return Ok("invalid_source");
                }
            };
            if checkpoint
                .descriptor
                .as_ref()
                .is_some_and(|was| *was != descriptor)
            {
                checkpoint.halted = true;
                save(conn, &checkpoint)?;
                return Ok("discontinuity");
            }
            let Some(sample) = sample else {
                return Ok("unavailable");
            };
            let mut candidate = checkpoint.clone();
            let accepted = match candidate.observe(sample, now) {
                Ok(accepted) => accepted,
                Err(code) => return Ok(code),
            };
            candidate.descriptor = Some(descriptor);
            let definition = &candidate.declaration.definition;
            if accepted {
                let mut plan = sample_plan(&candidate, state.as_ref(), sample, false)?;
                if monetary_overflow(conn, definition, &plan)? {
                    drop(plan);
                    plan = sample_plan(&candidate, state.as_ref(), sample, true)?;
                    if monetary_overflow(conn, definition, &plan)? {
                        return Err(Rejected::InvalidInput.into());
                    }
                }
                candidate.pricing = plan.pricing;
                // Permanent writer marker, intention and source checkpoint are
                // saved before any named balance, in this same transaction.
                save(conn, &candidate)?;
                for input in &plan.inputs {
                    periodic::apply(conn, definition, input)?;
                }
            } else if candidate != checkpoint {
                save(conn, &candidate)?;
            }
            Ok(if candidate.halted {
                "discontinuity"
            } else if candidate.first_anchor.is_none() {
                "initializing"
            } else if !accepted
                && candidate.last_seen.is_some_and(|r| {
                    candidate
                        .tracker
                        .is_some_and(|t| !same_index(r.kwh, t.last.kwh))
                })
            {
                "suspect"
            } else {
                "ready"
            })
        })
    }
    pub(crate) fn source_info(
        &self,
        declaration: &Declaration,
        name: &str,
        now: u64,
    ) -> PeriodicInfo {
        let mut info = PeriodicInfo::empty(declaration, name);
        let result = (|| -> Result<(), EnergyError> {
            let conn = self.sqlite()?.conn();
            let Some(checkpoint) = load(&conn, &declaration.definition.id)? else {
                return Ok(());
            };
            let definition = &checkpoint.declaration.definition;
            let state = periodic::load(&conn, definition)?;
            pricing_matches(&checkpoint, state.as_ref())?;
            if let Some(pricing) = checkpoint.pricing.as_ref() {
                info.pricing = pricing.info();
            }
            // Windows follow the durable identity even if the active config
            // tries to reassign it. No reinterpretation of acquired balances.
            info.point.clone_from(&checkpoint.declaration.point);
            info.meter.clone_from(&checkpoint.declaration.meter);
            info.source = definition.source;
            info.producer.clone_from(&checkpoint.declaration.producer);
            if definition.source == Source::Delta {
                let delivery = checkpoint
                    .operations
                    .as_ref()
                    .and_then(|o| o.delivery.as_ref());
                info.delivery_sequence =
                    delivery.and_then(|r| r.request.delivery().map(|(_, s, _, _)| s));
                info.last_delta_kwh =
                    delivery.and_then(|r| r.request.delivery().and_then(|(_, _, _, kwh)| kwh));
                info.source_available = state.as_ref().is_some_and(|s| s.snapshot.available);
            }
            info.cycle = definition.cycle;
            info.timezone.clone_from(&definition.timezone);
            info.activated_at = Some(checkpoint.activated_at);
            let tz = definition.zone()?;
            let step = step(definition.cycle);
            let start = report::floor(now, step, &tz)?;
            let end = report::next(start, step, &tz)?;
            let previous = report::floor(start.saturating_sub(1), step, &tz)?;
            info.current = Some(source_window(&conn, &checkpoint, start, end)?);
            info.previous = Some(source_window(&conn, &checkpoint, previous, start)?);
            if info
                .current
                .as_ref()
                .is_some_and(|w| w.cost_status == "invalid")
                || info
                    .previous
                    .as_ref()
                    .is_some_and(|w| w.cost_status == "invalid")
            {
                info.pricing.status = "integrity_error";
            }
            if let Some(state) = state {
                info.sequence = state.snapshot.sequence;
                info.consumed_at = Some(state.snapshot.ts);
                info.source_kwh = state.snapshot.source_kwh;
            }
            info.status = if checkpoint.declaration != *declaration {
                "binding_changed"
            } else if checkpoint.halted {
                "discontinuity"
            } else if info.sequence == 0 {
                "initializing"
            } else if definition.source == Source::Delta && !info.source_available {
                "unavailable"
            } else if checkpoint.last_seen.is_some_and(|r| {
                checkpoint
                    .tracker
                    .is_some_and(|t| !same_index(r.kwh, t.last.kwh))
            }) {
                "suspect"
            } else {
                "ready"
            }
            .into();
            Ok(())
        })();
        if result.is_err() {
            info.status = "storage_error".into();
            info.pricing.status = "storage_error";
        }
        if !matches!(
            info.status.as_str(),
            "discontinuity" | "binding_changed" | "storage_error"
        ) && let Some(status) = self
            .source_errors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&info.id)
        {
            info.status.clone_from(status);
        }
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meter::HOUR_MS as H;
    use crate::periodic::{Basis, Cycle, Definition, Source};

    fn declaration(id: &str, cycle: Cycle) -> Declaration {
        Declaration {
            definition: Definition {
                id: id.into(),
                cycle,
                timezone: "Europe/Paris".into(),
                source: Source::Cumulative,
                basis: Basis::Measured,
            },
            meter: Some("index".into()),
            point: Some("synthetic:meter/index".into()),
            max_power_kw: Some(36.0),
            normalization: "tracker-v1/never/unfiltered".into(),
            producer: None,
        }
    }
    fn descriptor() -> Descriptor {
        Descriptor {
            instance: "synthetic".into(),
            manufacturer: None,
            model: Some("M1".into()),
            unit: "kWh".into(),
            factor: 1.0,
            basis: Basis::Measured,
        }
    }
    fn sample(
        store: &Store,
        d: &Declaration,
        ts: u64,
        kwh: f64,
    ) -> Result<&'static str, EnergyError> {
        store.source_update(d, Ok(descriptor()), Some(Reading { kwh, ts }), ts)
    }
    fn at(s: &str) -> u64 {
        u64::try_from(s.parse::<jiff::Timestamp>().unwrap().as_millisecond()).unwrap()
    }
    fn checkpoint(store: &Store, d: &Declaration) -> Checkpoint {
        load(&store.conn(), &d.definition.id).unwrap().unwrap()
    }
    fn balances(store: &Store, d: &Declaration) -> Vec<crate::periodic::Balance> {
        store
            .periodic_balances(&d.definition, 0, i64::MAX as u64)
            .unwrap()
    }
    fn tables(store: &Store) -> serde_json::Value {
        let conn = store.conn();
        let mut s = conn
            .prepare("SELECT meter, checkpoint FROM periodic_source ORDER BY meter")
            .unwrap();
        let checkpoints: Vec<(String, String)> = s
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut s = conn
            .prepare("SELECT meter, state FROM periodic_state ORDER BY meter")
            .unwrap();
        let states: Vec<(String, String)> = s
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut s = conn
            .prepare("SELECT meter, cycle, consumed FROM periodic_balance ORDER BY meter,cycle")
            .unwrap();
        let amounts: Vec<(String, i64, f64)> = s
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        serde_json::json!([checkpoints, states, amounts])
    }
    /// An index in Wh becomes kWh with up to seventeen digits. Kept, then read
    /// back, it is still the same: seen again at once it contradicts nothing,
    /// and seen again later the meter has not gone backwards.
    #[test]
    fn an_index_kept_then_read_back_is_still_the_same() {
        for later in [0, H / 2] {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            store.source_activate(&d, H).unwrap();
            for step in 0..100_u32 {
                let at = (2 + u64::from(step)) * H;
                let kwh = (12_345_678.008 + f64::from(step)) * 0.001;
                assert_eq!(sample(&store, &d, at, kwh).unwrap(), "ready");
                let again = sample(&store, &d, at + later, kwh).unwrap();
                assert_eq!(again, "ready", "{kwh} kWh, {later} ms later");
            }
        }
    }

    /// An earlier version read numbers back a last digit or so away, and kept
    /// them so in the tracker, in the reducer or in both. Its meter, at rest
    /// during the update, has not gone backwards: it is ready, and used nothing.
    #[test]
    fn an_index_kept_a_few_digits_too_high_is_still_the_same() {
        let kwh = 93_677.93 * 0.001;
        let high = |digits| (0..digits).fold(kwh, |kwh: f64, _| kwh.next_up());
        for (tracker, reducer) in [(1, 1), (3, 3), (1, 0), (0, 1)] {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            store.source_activate(&d, H).unwrap();
            assert_eq!(sample(&store, &d, 2 * H, kwh).unwrap(), "ready");
            let mut kept = serde_json::to_value(checkpoint(&store, &d)).unwrap();
            if tracker > 0 {
                kept["tracker"]["last"]["kwh"] = serde_json::json!(high(tracker));
                kept["tracker"]["suspect"] = serde_json::json!([{ "kwh": kwh, "ts": 3 * H }, 1]);
                kept["last_seen"] = serde_json::json!({ "kwh": kwh, "ts": 3 * H });
            }
            save(&store.conn(), &serde_json::from_value(kept).unwrap()).unwrap();
            let state = "SELECT state FROM periodic_state WHERE meter = ?1";
            let id = &d.definition.id;
            let text: String = store
                .conn()
                .query_row(state, [id], |row| row.get(0))
                .unwrap();
            let mut kept: serde_json::Value = serde_json::from_str(&text).unwrap();
            kept["anchor"][1] = serde_json::json!(high(reducer));
            kept["snapshot"]["source_kwh"] = serde_json::json!(high(reducer));
            store
                .conn()
                .execute(
                    "UPDATE periodic_state SET state = ?2 WHERE meter = ?1",
                    params![id, kept.to_string()],
                )
                .unwrap();
            // First seen again two days later: each of them used nothing.
            for at in 50..55 {
                let status = sample(&store, &d, at * H, kwh).unwrap();
                assert_eq!(status, "ready", "{tracker} {reducer}, hour {at}");
                assert_eq!(store.source_info(&d, "Day", at * H).status, "ready");
            }
            let days = balances(&store, &d);
            assert_eq!(days.len(), 3);
            for day in days {
                assert_eq!(day.consumed_kwh, 0.0);
                assert!(!day.allocation_estimated);
            }
            assert_eq!(sample(&store, &d, 55 * H, kwh + 0.007).unwrap(), "ready");
        }
    }

    #[test]
    fn source_activation_absence_equal_zero_and_observation_filters() {
        let store = Store::memory();
        let d = declaration("day", Cycle::Day);
        store.source_activate(&d, H).unwrap();
        assert_eq!(sample(&store, &d, H, 100.0).unwrap(), "initializing");
        assert_eq!(checkpoint(&store, &d).activated_at, H);
        assert_eq!(store.source_info(&d, "Day", 2 * H).sequence, 0);
        assert_eq!(sample(&store, &d, 2 * H, 100.0).unwrap(), "ready");
        assert!(balances(&store, &d).is_empty());
        let before = tables(&store);
        assert_eq!(sample(&store, &d, 2 * H, 100.0).unwrap(), "ready");
        assert_eq!(sample(&store, &d, 2 * H, 99.0).unwrap(), "conflict");
        assert_eq!(sample(&store, &d, H + 1, 101.0).unwrap(), "out_of_order");
        assert_eq!(
            store
                .source_update(
                    &d,
                    Ok(descriptor()),
                    Some(Reading {
                        kwh: 101.0,
                        ts: 4 * H
                    }),
                    3 * H
                )
                .unwrap(),
            "future"
        );
        assert_eq!(tables(&store), before);
        sample(&store, &d, 3 * H, 100.0).unwrap();
        let b = balances(&store, &d);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].consumed_kwh, 0.0);
        assert_eq!(store.source_info(&d, "Day", 3 * H).sequence, 2);
        let before = tables(&store);
        assert_eq!(
            store
                .source_update(&d, Ok(descriptor()), None, 4 * H)
                .unwrap(),
            "unavailable"
        );
        assert_eq!(tables(&store), before);
    }
    #[test]
    fn source_suspect_survives_reopen_glitch_recovers_and_rebase_halts() {
        let path = std::env::temp_dir().join(format!(
            "moli-source-checkpoint-{}-{}.db",
            std::process::id(),
            moli_core::now_ms()
        ));
        let d = declaration("day", Cycle::Day);
        {
            let store = Store::open(&path).unwrap();
            store.source_activate(&d, H).unwrap();
            sample(&store, &d, 2 * H, 100.0).unwrap();
            assert_eq!(sample(&store, &d, 3 * H, 99.0).unwrap(), "suspect");
            assert_eq!(store.source_info(&d, "Day", 3 * H).sequence, 1);
        }
        let store = Store::open(&path).unwrap();
        store.source_activate(&d, 4 * H).unwrap();
        assert_eq!(checkpoint(&store, &d).activated_at, H);
        let before = tables(&store);
        assert_eq!(sample(&store, &d, 3 * H, 99.0).unwrap(), "suspect");
        assert_eq!(tables(&store), before);
        assert_eq!(sample(&store, &d, 4 * H, 101.0).unwrap(), "ready");
        assert_eq!(
            balances(&store, &d)
                .iter()
                .map(|b| b.consumed_kwh)
                .sum::<f64>(),
            1.0
        );
        for (ts, value) in [(5 * H, 50.0), (6 * H, 50.5), (7 * H, 51.0)] {
            sample(&store, &d, ts, value).unwrap();
        }
        assert!(checkpoint(&store, &d).halted);
        assert_eq!(store.source_info(&d, "Day", 7 * H).sequence, 2);
        let before = tables(&store);
        assert_eq!(sample(&store, &d, 8 * H, 102.0).unwrap(), "discontinuity");
        assert_eq!(tables(&store), before);
        drop(store);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn source_binding_manual_ownership_and_dormant_quota_are_enforced() {
        let store = Store::memory();
        let d = declaration("day", Cycle::Day);
        store.source_activate(&d, H).unwrap();
        sample(&store, &d, 2 * H, 100.0).unwrap();
        assert!(
            store
                .periodic_apply(
                    &d.definition,
                    &Input {
                        sequence: 2,
                        ts: 3 * H,
                        change: Change::Sample { kwh: 101.0 }
                    }
                )
                .is_err()
        );
        let mut changed = d.clone();
        changed.point = Some("synthetic:other/index".into());
        assert_eq!(
            sample(&store, &changed, 3 * H, 101.0).unwrap(),
            "binding_changed"
        );
        assert!(checkpoint(&store, &d).halted);
        for i in 1..MAX_METERS {
            store
                .source_activate(&declaration(&format!("d{i}"), Cycle::Day), H)
                .unwrap();
        }
        assert!(matches!(
            store.source_activate(&declaration("overflow", Cycle::Day), H),
            Err(EnergyError::Periodic(Rejected::Limit))
        ));
        assert!(matches!(
            store.periodic_apply(
                &declaration("standalone", Cycle::Day).definition,
                &Input {
                    sequence: 1,
                    ts: 2 * H,
                    change: Change::Sample { kwh: 0.0 }
                }
            ),
            Err(EnergyError::Periodic(Rejected::Limit))
        ));
        assert_eq!(count(&store.conn()).unwrap(), 128);
        let store = Store::memory();
        store
            .periodic_apply(
                &d.definition,
                &Input {
                    sequence: 1,
                    ts: 2 * H,
                    change: Change::Sample { kwh: 0.0 },
                },
            )
            .unwrap();
        assert!(store.source_activate(&d, H).is_err());
        assert!(!owned(&store.conn(), "day").unwrap());
    }
    #[test]
    fn source_descriptor_change_halts_without_discarding_acquired_balances() {
        let store = Store::memory();
        let d = declaration("day", Cycle::Day);
        store.source_activate(&d, H).unwrap();
        sample(&store, &d, 2 * H, 100.0).unwrap();
        sample(&store, &d, 3 * H, 101.0).unwrap();
        let amounts = balances(&store, &d);
        let mut changed = descriptor();
        changed.unit = "Wh".into();
        changed.factor = 0.001;
        assert_eq!(
            store
                .source_update(
                    &d,
                    Ok(changed),
                    Some(Reading {
                        kwh: 0.102,
                        ts: 4 * H
                    }),
                    4 * H
                )
                .unwrap(),
            "discontinuity"
        );
        assert_eq!(balances(&store, &d), amounts);
    }
    #[test]
    fn source_dst_month_windows_and_fragment_limit_have_no_double_consumption() {
        for (from, to, hours) in [
            ("2026-03-28T23:00:00Z", "2026-03-29T22:00:00Z", 23),
            ("2026-10-24T22:00:00Z", "2026-10-25T23:00:00Z", 25),
        ] {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            let from = at(from);
            let to = at(to);
            store.source_activate(&d, from - 1).unwrap();
            sample(&store, &d, from, 100.0).unwrap();
            sample(&store, &d, to, 101.0).unwrap();
            let info = store.source_info(&d, "Day", from + H);
            let current = info.current.unwrap();
            assert_eq!(current.to - current.from, hours * H);
            assert_eq!(current.kwh, Some(1.0));
            sample(&store, &d, to, 101.0).unwrap();
            assert_eq!(balances(&store, &d).len(), 1);
        }
        let store = Store::memory();
        let d = declaration("month", Cycle::Month);
        let from = at("2026-01-31T22:00:00Z");
        store.source_activate(&d, from - 1).unwrap();
        sample(&store, &d, from, 100.0).unwrap();
        sample(&store, &d, from + 2 * H, 102.0).unwrap();
        let info = store.source_info(&d, "Month", from + 2 * H);
        assert_eq!(info.previous.unwrap().kwh, Some(1.0));
        assert_eq!(info.current.unwrap().kwh, Some(1.0));
        let d = declaration("too_long", Cycle::Day);
        store.source_activate(&d, from - 1).unwrap();
        sample(&store, &d, from, 0.0).unwrap();
        let before = tables(&store);
        assert!(sample(&store, &d, from + 513 * 24 * H, 10.0).is_err());
        assert_eq!(tables(&store), before);
    }
    #[test]
    fn source_sql_and_real_deferred_commit_failure_leave_all_checkpoints_retryable() {
        for commit_failure in [false, true] {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            store.source_activate(&d, H).unwrap();
            sample(&store, &d, 2 * H, 100.0).unwrap();
            let before = tables(&store);
            if commit_failure {
                store.conn().execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE source_guard(id INTEGER PRIMARY KEY); CREATE TABLE source_child(id INTEGER REFERENCES source_guard(id) DEFERRABLE INITIALLY DEFERRED); CREATE TRIGGER fail_source AFTER UPDATE ON periodic_source BEGIN INSERT INTO source_child VALUES(1); END;").unwrap();
            } else {
                store.conn().execute_batch("CREATE TRIGGER fail_source BEFORE UPDATE ON periodic_source BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
            }
            assert!(sample(&store, &d, 3 * H, 101.0).is_err());
            assert_eq!(tables(&store), before);
            assert_eq!(store.source_info(&d, "Day", 3 * H).sequence, 1);
            assert_eq!(
                store
                    .conn()
                    .pragma_query_value::<i64, _>(None, "synchronous", |r| r.get(0))
                    .unwrap(),
                1
            );
            if commit_failure {
                assert_eq!(
                    store
                        .conn()
                        .query_row("SELECT count(*) FROM source_child", [], |r| r
                            .get::<_, i64>(0))
                        .unwrap(),
                    0
                );
            }
            store
                .conn()
                .execute_batch("DROP TRIGGER fail_source")
                .unwrap();
            sample(&store, &d, 3 * H, 101.0).unwrap();
            sample(&store, &d, 3 * H, 101.0).unwrap();
            assert_eq!(store.source_info(&d, "Day", 3 * H).sequence, 2);
            assert_eq!(balances(&store, &d)[0].consumed_kwh, 1.0);
        }
    }
    #[test]
    fn source_retry_after_a_lost_result_reads_the_durable_checkpoint() {
        let store = Store::memory();
        let d = declaration("day", Cycle::Day);
        store.source_activate(&d, H).unwrap();
        sample(&store, &d, 2 * H, 100.0).unwrap();
        // Simulation of losing an already committed result, not an injected
        // failure of PRAGMA restoration. No claim of NORMAL on every error.
        let _lost = sample(&store, &d, 3 * H, 101.0);
        store.source_status("day", "storage_error");
        let before = tables(&store);
        sample(&store, &d, 3 * H, 101.0).unwrap();
        assert_eq!(tables(&store), before);
        assert_eq!(balances(&store, &d)[0].consumed_kwh, 1.0);
    }
    type FixtureUpdate = (
        &'static str,
        moli_core::Value,
        tokio::sync::oneshot::Sender<()>,
    );
    async fn metadata_hub() -> (
        moli_runtime::Hub,
        tokio_util::sync::CancellationToken,
        tokio::task::JoinHandle<()>,
        tokio::sync::mpsc::Sender<FixtureUpdate>,
    ) {
        use moli_core::{Access, Device, Kind, PointSpec, Semantic, Unit};
        use moli_runtime::{BoxFuture, Driver, DriverCtx, Hub, HubOptions, spawn_driver};
        use std::sync::{Arc, Mutex};
        use tokio_util::sync::CancellationToken;
        struct Metadata {
            ready: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
            updates: Mutex<Option<tokio::sync::mpsc::Receiver<FixtureUpdate>>>,
        }
        impl Driver for Metadata {
            fn kind(&self) -> &'static str {
                "synthetic"
            }
            fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>> {
                let mut updates = self.updates.lock().unwrap().take().unwrap();
                Box::pin(async move {
                    let id = ctx.device_id("meter");
                    ctx.upsert_device(Device {
                        id: id.clone(),
                        instance: ctx.instance().clone(),
                        native_name: "Measured index".into(),
                        manufacturer: None,
                        model: None,
                        description: None,
                        native_room: None,
                        members: vec![],
                        points: vec![
                            PointSpec {
                                key: "index".into(),
                                label: "Index".into(),
                                semantic: Semantic::Energy,
                                kind: Kind::Numeric {
                                    min: Some(0.0),
                                    max: None,
                                    step: None,
                                },
                                unit: Some(Unit::KiloWattHour),
                                access: Access {
                                    read: true,
                                    write: false,
                                },
                            },
                            PointSpec {
                                key: "period".into(),
                                label: "Period".into(),
                                semantic: Semantic::Other,
                                kind: Kind::Text,
                                unit: None,
                                access: Access {
                                    read: true,
                                    write: false,
                                },
                            },
                        ],
                    });
                    ctx.set_availability(&id, true);
                    ctx.ready();
                    let _ = self.ready.lock().unwrap().take().unwrap().send(());
                    while let Some((key, value, ack)) = updates.recv().await {
                        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                        ctx.pulse_state(&id, key, value);
                        let _ = ack.send(());
                    }
                    Ok(())
                })
            }
        }
        let hub = Hub::new(HubOptions::default()).unwrap();
        let stop = CancellationToken::new();
        let (send, wait) = tokio::sync::oneshot::channel();
        let (updates, receiver) = tokio::sync::mpsc::channel(4);
        let driver = spawn_driver(
            &hub,
            "synthetic".into(),
            Arc::new(Metadata {
                ready: Mutex::new(Some(send)),
                updates: Mutex::new(Some(receiver)),
            }),
            stop.clone(),
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), wait)
            .await
            .unwrap()
            .unwrap();
        (hub, stop, driver, updates)
    }
    async fn publish_fixture_state(
        recorder: &mut crate::Recorder,
        updates: &tokio::sync::mpsc::Sender<FixtureUpdate>,
        key: &'static str,
        value: moli_core::Value,
    ) {
        let (send, wait) = tokio::sync::oneshot::channel();
        updates.send((key, value, send)).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), wait)
            .await
            .unwrap()
            .unwrap();
        replay_fixture_state(recorder, key).await;
    }
    async fn replay_fixture_state(recorder: &mut crate::Recorder, key: &str) {
        let point = moli_core::PointId::from(format!("synthetic:meter/{key}"));
        let sample = recorder.hub.state(&point).unwrap();
        recorder
            .on_state(point.as_str(), &sample.value, sample.ts)
            .await;
    }
    #[tokio::test]
    async fn source_recorder_calendar_and_hourly_failures_are_independent() {
        use moli_core::Value;
        use std::sync::Arc;
        let (hub, stop, driver, updates) = metadata_hub().await;
        let config:crate::Config=serde_json::from_value(serde_json::json!({
            "tariff":{"period":"synthetic:meter/period","prices":{"peak":0.2}},
            "meter":[{"id":"index","name":"Measured index","point":"synthetic:meter/index","role":"total","reset":"never"}],
            "periodic":[{"id":"day","name":"Day","meter":"index","cycle":"day"},{"id":"month","name":"Month","meter":"index","cycle":"month"}]
        })).unwrap();
        config.check().unwrap();
        let store = Arc::new(Store::memory());
        let declarations: Vec<_> = config
            .periodic
            .iter()
            .map(|p| Declaration::of(&config, p).unwrap())
            .collect();
        for d in &declarations {
            store.source_activate(d, moli_core::now_ms()).unwrap();
        }
        let mut recorder = crate::Recorder::new(
            hub,
            config,
            std::collections::HashMap::new(),
            Arc::clone(&store),
        );
        // Real Hub publications/ACK and Sample.ts, with no fabricated event payload.
        // The separate source_dst_month_windows test retains synthetic DST coverage.
        publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.0)).await;
        publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.25)).await;
        for d in &declarations {
            assert_eq!(
                store
                    .source_info(d, "Counter", moli_core::now_ms())
                    .sequence,
                2
            );
        }
        assert_eq!(
            balances(&store, &declarations[0])
                .iter()
                .map(|b| b.consumed_kwh)
                .sum::<f64>(),
            0.25
        );
        assert!(
            store.last_readings().unwrap().is_empty(),
            "unknown tariff is independent"
        );
        publish_fixture_state(
            &mut recorder,
            &updates,
            "period",
            Value::Text("peak".into()),
        )
        .await;
        assert_eq!(store.last_readings().unwrap()["index"].kwh, 100.25);
        store.conn().execute_batch("CREATE TRIGGER fail_hour BEFORE INSERT ON meter_last BEGIN SELECT RAISE(ABORT,'synthetic hour failure'); END;").unwrap();
        publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.5)).await;
        assert_eq!(
            store.last_readings().unwrap()["index"].kwh,
            100.25,
            "hourly checkpoint cannot advance on failed write"
        );
        assert_eq!(
            store
                .source_info(&declarations[0], "Day", moli_core::now_ms())
                .sequence,
            3
        );
        store.conn().execute_batch("DROP TRIGGER fail_hour; CREATE TRIGGER fail_source BEFORE UPDATE ON periodic_source BEGIN SELECT RAISE(ABORT,'synthetic source failure'); END;").unwrap();
        publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.75)).await;
        assert_eq!(store.last_readings().unwrap()["index"].kwh, 100.75);
        assert_eq!(
            store
                .source_info(&declarations[0], "Day", moli_core::now_ms())
                .sequence,
            3
        );
        store
            .conn()
            .execute_batch("DROP TRIGGER fail_source")
            .unwrap();
        replay_fixture_state(&mut recorder, "index").await;
        assert_eq!(
            store
                .source_info(&declarations[0], "Day", moli_core::now_ms())
                .sequence,
            4
        );
        assert_eq!(
            balances(&store, &declarations[0])
                .iter()
                .map(|b| b.consumed_kwh)
                .sum::<f64>(),
            0.75
        );
        stop.cancel();
        driver.await.unwrap();
    }

    mod periodic_source_r1 {
        use super::*;

        fn retained_rows(store: &Store, id: &str) -> serde_json::Value {
            serde_json::Value::Array(
                tables(store)
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|table| {
                        serde_json::Value::Array(
                            table
                                .as_array()
                                .unwrap()
                                .iter()
                                .filter(|row| row[0].as_str() == Some(id))
                                .cloned()
                                .collect(),
                        )
                    })
                    .collect(),
            )
        }

        fn future_month_checkpoint(
            store: &Store,
            declaration: &Declaration,
            observation: &Observation,
        ) {
            let reading = observation.sample.unwrap();
            let reset = crate::periodic_operations::OperationRequest::Reset {
                request_id: "month_setup".into(),
                expected_revision: 0,
                candidate: crate::periodic_operations::ResetCandidate {
                    descriptor: observation.descriptor.clone().unwrap(),
                    ts: reading.ts,
                    kwh: reading.kwh,
                },
                accept_replacement: false,
            };
            store
                .source_operation(
                    declaration,
                    &reset,
                    Some(observation),
                    PriceRequest::new(None, "EUR").unwrap(),
                    moli_core::now_ms(),
                )
                .unwrap();
            let mut future = serde_json::to_value(checkpoint(store, declaration)).unwrap();
            future["operations"]["version"] = serde_json::json!(2);
            let encoded = serde_json::to_string(&future).unwrap();
            store
                .conn()
                .execute(
                    "UPDATE periodic_source SET checkpoint=?2 WHERE meter=?1",
                    params!["month", encoded],
                )
                .unwrap();
        }

        #[tokio::test]
        async fn future_checkpoint_only_blocks_its_own_fanout() {
            use moli_core::Value;
            use std::sync::Arc;
            use std::time::Duration;
            let (hub, stop, mut driver, updates) = metadata_hub().await;
            let mut work = tokio::spawn(async move {
                let config: crate::Config = serde_json::from_value(serde_json::json!({
                    "max_power_kw":1e9,
                    "meter":[{"id":"index","name":"Index","point":"synthetic:meter/index","role":"total","reset":"never"}],
                    "periodic":[{"id":"day","name":"Day","meter":"index","cycle":"day"},
                        {"id":"month","name":"Month","meter":"index","cycle":"month"}]
                })).unwrap();
                config.check().unwrap();
                let declarations: Vec<_> = config
                    .periodic
                    .iter()
                    .map(|entry| Declaration::of(&config, entry).unwrap())
                    .collect();
                let store = Arc::new(Store::memory());
                for declaration in &declarations {
                    store
                        .source_activate_pricing(declaration, None, "EUR", moli_core::now_ms())
                        .unwrap();
                }
                let mut recorder = crate::Recorder::new(
                    hub,
                    config,
                    std::collections::HashMap::new(),
                    Arc::clone(&store),
                );
                publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.0)).await;
                // First create a valid operations-v1 checkpoint. Only its
                // version is then changed to a future format on the month ID.
                let observation =
                    crate::periodic_source::observation(&recorder.hub, "synthetic:meter/index");
                future_month_checkpoint(&store, &declarations[1], &observation);
                let before = retained_rows(&store, "month");
                publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.2)).await;
                let after_event = store.source_info(&declarations[0], "Day", moli_core::now_ms());
                recorder.read_periodic().await;
                let after_tick = store.source_info(&declarations[0], "Day", moli_core::now_ms());
                publish_fixture_state(&mut recorder, &updates, "index", Value::Float(100.4)).await;
                let day = store.source_info(&declarations[0], "Day", moli_core::now_ms());
                let month = store.source_info(&declarations[1], "Month", moli_core::now_ms());
                let quantity: f64 = balances(&store, &declarations[0])
                    .iter()
                    .map(|row| row.consumed_kwh)
                    .sum();
                (
                    before,
                    retained_rows(&store, "month"),
                    after_event,
                    after_tick,
                    day,
                    month,
                    quantity,
                )
            });
            let result = tokio::time::timeout(Duration::from_secs(20), &mut work).await;
            if result.is_err() {
                work.abort();
                let _ = work.await;
            }
            stop.cancel();
            let collected = if let Ok(result) =
                tokio::time::timeout(Duration::from_secs(5), &mut driver).await
            {
                result.is_ok()
            } else {
                driver.abort();
                let _ = driver.await;
                false
            };
            assert!(
                collected,
                "synthetic driver must be harvested before the oracle"
            );
            let (before, after, event, tick, day, month, quantity) = result.unwrap().unwrap();
            assert_eq!(
                after, before,
                "future checkpoint, reducer and rows must stay untouched"
            );
            assert_eq!(month.status, "storage_error");
            assert_eq!(
                event.sequence, 2,
                "a refused month must not block a valid day"
            );
            assert_eq!(event.status, "ready");
            assert_eq!(
                tick.sequence, event.sequence,
                "equal reread must not double count"
            );
            assert_eq!(tick.status, "ready");
            assert_eq!(day.sequence, 3);
            assert_eq!(day.status, "ready");
            assert!((day.source_kwh.unwrap() - 100.4).abs() < 1e-9);
            assert!((quantity - 0.4).abs() < 1e-9);
        }
    }

    mod pricing_tests {
        use super::*;
        use serde_json::{Value as Json, json};

        type StoredBalanceRow = (String, i64, String, f64, f64, Option<f64>, bool);

        fn activate(store: &Store, d: &Declaration, price: Option<f64>, currency: &str, at: u64) {
            store
                .source_activate_pricing(d, price, currency, at)
                .unwrap();
        }

        // The request comes from this scenario's configuration, never from
        // the durable checkpoint being tested. Shadow only the inherited
        // sample helper inside this new pricing-test module.
        fn sample(
            store: &Store,
            d: &Declaration,
            ts: u64,
            kwh: f64,
            price: Option<f64>,
            currency: &str,
        ) -> Result<&'static str, EnergyError> {
            store.source_update_pricing(
                d,
                Ok(descriptor()),
                Some(Reading { kwh, ts }),
                PriceRequest::new(price, currency)?,
                ts,
            )
        }

        fn dto(store: &Store, d: &Declaration, now: u64) -> Json {
            serde_json::to_value(store.source_info(d, "Counter", now)).unwrap()
        }

        fn window(row: &Json) -> &Json {
            [&row["current"], &row["previous"]]
                .into_iter()
                .find(|w| w["kwh"].is_number())
                .expect("an observed quantity must have a window")
        }

        fn checkpoint_json(store: &Store, d: &Declaration) -> Json {
            let text: String = store
                .conn()
                .query_row(
                    "SELECT checkpoint FROM periodic_source WHERE meter=?1",
                    [&d.definition.id],
                    |r| r.get(0),
                )
                .unwrap();
            serde_json::from_str(&text).unwrap()
        }

        fn all_tables(store: &Store) -> Json {
            let conn = store.conn();
            let mut stmt = conn.prepare(
                "SELECT meter,cycle,tariff,consumed,correction,cost,estimated FROM periodic_balance ORDER BY meter,cycle,tariff",
            ).unwrap();
            let rows: Vec<StoredBalanceRow> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            drop(stmt);
            drop(conn);
            json!({"source_and_state":tables(store),"balances":rows})
        }

        fn known_balance(store: &Store, d: &Declaration) -> crate::periodic::Balance {
            balances(store, d)
                .into_iter()
                .find(|b| b.tariff.as_deref() == Some("configured"))
                .expect("configured price must persist in its own compartment")
        }

        fn close(a: f64, b: f64) {
            assert!((a - b).abs() <= 1e-10, "expected {b}, observed {a}");
        }

        struct Database(std::path::PathBuf);
        impl Database {
            fn new() -> Self {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let dir =
                    std::env::temp_dir().join(format!("moli-pricing-{}-{id}", std::process::id()));
                std::fs::create_dir(&dir).unwrap();
                Self(dir)
            }
            fn path(&self) -> std::path::PathBuf {
                self.0.join("energy.db")
            }
        }
        impl Drop for Database {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn source_pricing_snapshot_boundary_after_equal_sample() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 100.0, Some(0.2), "EUR").unwrap();
            assert_eq!(checkpoint(&store, &d).tracker.unwrap().last.ts, 2 * H);
            assert_eq!(
                periodic::load(&store.conn(), &d.definition)
                    .unwrap()
                    .unwrap()
                    .snapshot
                    .ts,
                3 * H
            );
            activate(&store, &d, Some(0.4), "EUR", 3 * H + 1);
            sample(&store, &d, 4 * H, 101.0, Some(0.4), "EUR").unwrap();
            sample(&store, &d, 5 * H, 102.0, Some(0.4), "EUR").unwrap();
            let known = known_balance(&store, &d);
            close(known.cost.unwrap(), 0.4);
            close(known.consumed_kwh, 1.0);
            let row = dto(&store, &d, 5 * H);
            assert_eq!(row["pricing"]["applied_at"], 4 * H);
            assert!(
                window(&row)["cost"].is_null(),
                "the unproven bridge remains unknown"
            );
        }

        #[test]
        fn source_pricing_bridge_survives_reversion_and_reopen() {
            let db = Database::new();
            let d = declaration("day", Cycle::Day);
            {
                let store = Store::open(&db.path()).unwrap();
                activate(&store, &d, Some(0.2), "EUR", H);
                sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
                sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
                activate(&store, &d, Some(0.4), "EUR", 3 * H + 1);
            }
            {
                let store = Store::open(&db.path()).unwrap();
                activate(&store, &d, Some(0.2), "EUR", 3 * H + 2);
            }
            let store = Store::open(&db.path()).unwrap();
            let before = checkpoint_json(&store, &d);
            activate(&store, &d, Some(0.2), "EUR", 4 * H);
            assert_eq!(
                checkpoint_json(&store, &d),
                before,
                "same request cannot rearm on restart"
            );
            sample(&store, &d, 5 * H, 102.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 6 * H, 103.0, Some(0.2), "EUR").unwrap();
            let acquired = known_balance(&store, &d);
            close(acquired.consumed_kwh, 2.0);
            close(acquired.cost.unwrap(), 0.4);
            let unknown = balances(&store, &d)
                .into_iter()
                .find(|b| b.tariff.is_none())
                .unwrap();
            close(unknown.consumed_kwh, 1.0);
        }

        #[test]
        fn source_pricing_sample_before_or_at_arm_does_not_promote() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            activate(&store, &d, Some(0.4), "EUR", 4 * H);
            for (ts, kwh) in [(3 * H, 101.0), (4 * H, 102.0)] {
                store
                    .source_update_pricing(
                        &d,
                        Ok(descriptor()),
                        Some(Reading { kwh, ts }),
                        PriceRequest::new(Some(0.4), "EUR").unwrap(),
                        5 * H,
                    )
                    .unwrap();
            }
            let pending = dto(&store, &d, 5 * H);
            assert_eq!(pending["pricing"]["pending"], true);
            let durable = all_tables(&store);
            sample(&store, &d, 4 * H, 102.0, Some(0.4), "EUR").unwrap();
            assert_eq!(
                all_tables(&store),
                durable,
                "duplicate cannot promote or consume a tariff sequence"
            );
            sample(&store, &d, 5 * H, 99.0, Some(0.4), "EUR").unwrap();
            assert_eq!(
                dto(&store, &d, 5 * H)["pricing"]["pending"],
                true,
                "suspect cannot promote"
            );
            sample(&store, &d, 6 * H, 103.0, Some(0.4), "EUR").unwrap();
            sample(&store, &d, 7 * H, 104.0, Some(0.4), "EUR").unwrap();
            let known = known_balance(&store, &d);
            close(known.consumed_kwh, 1.0);
            close(known.cost.unwrap(), 0.4);
            assert_eq!(dto(&store, &d, 7 * H)["pricing"]["applied_at"], 6 * H);
        }

        #[test]
        fn source_pricing_none_zero_and_anchor_are_distinct() {
            for price in [None, Some(0.0)] {
                let store = Store::memory();
                let d = declaration("day", Cycle::Day);
                activate(&store, &d, price, "EUR", H);
                sample(&store, &d, 2 * H, 100.0, price, "EUR").unwrap();
                assert!(dto(&store, &d, 2 * H)["current"]["kwh"].is_null());
                sample(&store, &d, 3 * H, 100.0, price, "EUR").unwrap();
                let row = dto(&store, &d, 3 * H);
                assert_eq!(window(&row)["kwh"], 0.0);
                assert_eq!(
                    window(&row).get("cost"),
                    Some(&price.map_or(Json::Null, |_| json!(0.0))),
                    "missing cost field is not the additive nullable cost contract"
                );
                assert_eq!(
                    row["pricing"]["status"],
                    if price.is_some() {
                        "ready"
                    } else {
                        "unconfigured"
                    }
                );
            }
        }

        #[test]
        fn source_pricing_product_overflow_preserves_acquired_cost_and_energy() {
            let db = Database::new();
            let d = declaration("day", Cycle::Day);
            let acquired;
            {
                let store = Store::open(&db.path()).unwrap();
                activate(&store, &d, Some(0.2), "EUR", H);
                sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
                sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
                acquired = known_balance(&store, &d);
                activate(&store, &d, Some(1e308), "EUR", 3 * H + 1);
                sample(&store, &d, 4 * H, 102.0, Some(1e308), "EUR").unwrap();
                sample(&store, &d, 5 * H, 104.0, Some(1e308), "EUR").unwrap();
                assert_eq!(known_balance(&store, &d), acquired);
                let row = dto(&store, &d, 5 * H);
                assert_eq!(row["pricing"]["status"], "overflow");
                close(window(&row)["kwh"].as_f64().unwrap(), 4.0);
                assert!(window(&row)["cost"].is_null());
            }
            let store = Store::open(&db.path()).unwrap();
            let before = checkpoint_json(&store, &d);
            activate(&store, &d, Some(1e308), "EUR", 6 * H);
            assert_eq!(checkpoint_json(&store, &d), before);
            sample(&store, &d, 7 * H, 105.0, Some(1e308), "EUR").unwrap();
            assert_eq!(known_balance(&store, &d), acquired);
            close(
                window(&dto(&store, &d, 7 * H))["kwh"].as_f64().unwrap(),
                5.0,
            );
            assert_eq!(dto(&store, &d, 7 * H)["pricing"]["status"], "overflow");
        }

        #[test]
        fn source_pricing_addition_overflow_preserves_the_existing_row() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(1e308), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(1e308), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(1e308), "EUR").unwrap();
            let acquired = known_balance(&store, &d);
            assert!(acquired.cost.unwrap().is_finite());
            sample(&store, &d, 4 * H, 102.0, Some(1e308), "EUR").unwrap();
            assert_eq!(
                known_balance(&store, &d),
                acquired,
                "addition overflow cannot erase the known cost"
            );
            let row = dto(&store, &d, 4 * H);
            assert_eq!(row["pricing"]["status"], "overflow");
            close(window(&row)["kwh"].as_f64().unwrap(), 2.0);
            assert!(window(&row)["cost"].is_null());
        }

        #[test]
        fn source_pricing_sql_and_deferred_commit_roll_back_the_entire_lot() {
            for deferred in [false, true] {
                let store = Store::memory();
                let d = declaration("day", Cycle::Day);
                activate(&store, &d, Some(0.2), "EUR", H);
                sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
                activate(&store, &d, Some(0.4), "EUR", 2 * H + 1);
                let before = all_tables(&store);
                if deferred {
                    store.conn().execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE pricing_guard(id INTEGER PRIMARY KEY); CREATE TABLE pricing_child(id INTEGER REFERENCES pricing_guard(id) DEFERRABLE INITIALLY DEFERRED); CREATE TRIGGER fail_pricing AFTER UPDATE ON periodic_source BEGIN INSERT INTO pricing_child VALUES(1); END;").unwrap();
                } else {
                    store.conn().execute_batch("CREATE TRIGGER fail_pricing BEFORE UPDATE ON periodic_source BEGIN SELECT RAISE(ABORT,'synthetic pricing failure'); END;").unwrap();
                }
                assert!(matches!(
                    sample(&store, &d, 3 * H, 101.0, Some(0.4), "EUR"),
                    Err(EnergyError::Sql(_))
                ));
                assert_eq!(all_tables(&store), before);
                if deferred {
                    assert_eq!(
                        store
                            .conn()
                            .query_row("SELECT count(*) FROM pricing_child", [], |r| r
                                .get::<_, i64>(0))
                            .unwrap(),
                        0
                    );
                }
                store
                    .conn()
                    .execute_batch("DROP TRIGGER fail_pricing")
                    .unwrap();
                sample(&store, &d, 3 * H, 101.0, Some(0.4), "EUR").unwrap();
                let committed = all_tables(&store);
                // Lost-result simulation, not a PRAGMA restoration failure.
                let _lost = sample(&store, &d, 3 * H, 101.0, Some(0.4), "EUR");
                assert_eq!(all_tables(&store), committed);
                sample(&store, &d, 4 * H, 102.0, Some(0.4), "EUR").unwrap();
                close(known_balance(&store, &d).cost.unwrap(), 0.4);
            }
        }

        #[test]
        fn source_pricing_sentinel_rejects_foreign_or_third_compartment() {
            for extra in [1, 2] {
                let store = Store::memory();
                let d = declaration("day", Cycle::Day);
                activate(&store, &d, None, "EUR", H);
                sample(&store, &d, 2 * H, 100.0, None, "EUR").unwrap();
                sample(&store, &d, 3 * H, 101.0, None, "EUR").unwrap();
                let cycle = balances(&store, &d)[0].cycle_start;
                for name in ["foreign", "configured"].into_iter().take(extra) {
                    store.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,?3,50,0,1,0)", params![d.definition.id, i64::try_from(cycle).unwrap(), name]).unwrap();
                }
                let row = dto(&store, &d, 3 * H);
                assert!(
                    row["current"]["kwh"].is_null(),
                    "a partial sum must not hide an unexpected compartment"
                );
                let before = all_tables(&store);
                assert!(sample(&store, &d, 4 * H, 102.0, None, "EUR").is_err());
                assert_eq!(all_tables(&store), before);
            }
        }

        #[test]
        fn source_pricing_currency_mismatch_keeps_the_historical_currency() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
            let acquired = known_balance(&store, &d);
            activate(&store, &d, Some(0.3), "USD", 3 * H + 1);
            sample(&store, &d, 4 * H, 102.0, Some(0.3), "USD").unwrap();
            sample(&store, &d, 5 * H, 103.0, Some(0.3), "USD").unwrap();
            assert_eq!(known_balance(&store, &d), acquired);
            let row = dto(&store, &d, 5 * H);
            assert_eq!(row["status"], "ready");
            assert_eq!(row["pricing"]["currency"], "EUR");
            assert_eq!(row["pricing"]["status"], "currency_mismatch");
            close(window(&row)["kwh"].as_f64().unwrap(), 3.0);
            assert!(window(&row)["cost"].is_null());
        }

        // Exact old shape: the test must not accidentally accept a new field
        // through the current Checkpoint's optional pricing support.
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct LegacyCheckpoint {
            declaration: Declaration,
            activated_at: u64,
            descriptor: Option<Descriptor>,
            tracker: Option<crate::meter::Tracker>,
            last_seen: Option<Reading>,
            first_anchor: Option<u64>,
            halted: bool,
        }

        #[test]
        fn source_pricing_legacy_writer_refuses_after_price_removal() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            activate(&store, &d, None, "EUR", 2 * H + 1);
            sample(&store, &d, 3 * H, 101.0, None, "EUR").unwrap();
            let before = all_tables(&store);
            // A legacy writer loads strictly before reaching any UPDATE.
            let legacy_write = store.source_transaction(|conn| {
                let text: String = conn.query_row(
                    "SELECT checkpoint FROM periodic_source WHERE meter=?1",
                    [&d.definition.id],
                    |r| r.get(0),
                )?;
                let _legacy: LegacyCheckpoint = serde_json::from_str(&text)
                    .map_err(|_| EnergyError::Invalid("periodic.invalid_checkpoint".into()))?;
                conn.execute(
                    "UPDATE periodic_source SET checkpoint='{}' WHERE meter=?1",
                    [&d.definition.id],
                )?;
                Ok(())
            });
            assert!(
                legacy_write.is_err(),
                "a removed price must not remove the permanent writer barrier"
            );
            assert_eq!(all_tables(&store), before);
            assert_eq!(checkpoint_json(&store, &d)["pricing"]["version"], 1);
            assert!(
                store
                    .periodic_apply(
                        &d.definition,
                        &Input {
                            sequence: 100,
                            ts: 4 * H,
                            change: Change::Sample { kwh: 102.0 }
                        }
                    )
                    .is_err()
            );
            assert_eq!(all_tables(&store), before);
        }

        #[test]
        fn source_pricing_legacy_read_and_invalid_future_versions_are_distinct() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            // Deliberately seed the pre-pricing writer format before upgrade.
            store.source_activate(&d, H).unwrap();
            super::sample(&store, &d, 2 * H, 100.0).unwrap();
            super::sample(&store, &d, 3 * H, 101.0).unwrap();
            let mut old = checkpoint_json(&store, &d);
            old.as_object_mut().unwrap().remove("pricing");
            store
                .conn()
                .execute(
                    "UPDATE periodic_source SET checkpoint=?1 WHERE meter=?2",
                    params![old.to_string(), d.definition.id],
                )
                .unwrap();
            activate(&store, &d, Some(0.2), "EUR", 3 * H + 1);
            sample(&store, &d, 4 * H, 102.0, Some(0.2), "EUR").unwrap();
            assert!(window(&dto(&store, &d, 4 * H))["cost"].is_null());
            let upgraded = checkpoint_json(&store, &d);
            assert_eq!(upgraded["pricing"]["version"], 1);
            for version in [json!(0), json!(99), Json::Null] {
                let mut invalid = upgraded.clone();
                invalid["pricing"]["version"] = version;
                store
                    .conn()
                    .execute(
                        "UPDATE periodic_source SET checkpoint=?1 WHERE meter=?2",
                        params![invalid.to_string(), d.definition.id],
                    )
                    .unwrap();
                let before = all_tables(&store);
                assert!(
                    store
                        .source_activate_pricing(&d, Some(0.2), "EUR", 5 * H)
                        .is_err()
                );
                assert!(sample(&store, &d, 5 * H, 103.0, Some(0.2), "EUR").is_err());
                assert_eq!(all_tables(&store), before);
            }
        }

        #[test]
        fn source_pricing_limit_is_not_a_monetary_fallback() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(1e308), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(1e308), "EUR").unwrap();
            let before = all_tables(&store);
            assert!(matches!(
                sample(&store, &d, 2 * H + 513 * 24 * H, 110.0, Some(1e308), "EUR"),
                Err(EnergyError::Periodic(Rejected::Limit))
            ));
            assert_eq!(all_tables(&store), before);
        }

        #[test]
        fn source_pricing_dst_days_and_month_use_the_reducer_allocation() {
            for (from, to, hours) in [
                ("2026-03-28T23:00:00Z", "2026-03-29T22:00:00Z", 23),
                ("2026-10-24T22:00:00Z", "2026-10-25T23:00:00Z", 25),
            ] {
                let store = Store::memory();
                let d = declaration("day", Cycle::Day);
                let (from, to) = (at(from), at(to));
                activate(&store, &d, Some(0.2), "EUR", from - 1);
                sample(&store, &d, from, 100.0, Some(0.2), "EUR").unwrap();
                sample(&store, &d, to, 101.0, Some(0.2), "EUR").unwrap();
                let row = dto(&store, &d, from + H);
                assert_eq!(
                    row["current"]["to"].as_u64().unwrap()
                        - row["current"]["from"].as_u64().unwrap(),
                    hours * H
                );
                close(
                    row["current"]["cost"]
                        .as_f64()
                        .expect("fixed cost must survive DST"),
                    0.2,
                );
                let before = all_tables(&store);
                sample(&store, &d, to, 101.0, Some(0.2), "EUR").unwrap();
                assert_eq!(all_tables(&store), before);
            }
            let store = Store::memory();
            let d = declaration("month", Cycle::Month);
            let from = at("2026-01-31T22:00:00Z");
            activate(&store, &d, Some(0.2), "EUR", from - 1);
            sample(&store, &d, from, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, from + 2 * H, 102.0, Some(0.2), "EUR").unwrap();
            let row = dto(&store, &d, from + 2 * H);
            close(row["current"]["cost"].as_f64().unwrap(), 0.2);
            close(row["previous"]["cost"].as_f64().unwrap(), 0.2);
        }

        #[test]
        fn source_pricing_failed_activation_is_retried_inside_ingestion() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
            let before = all_tables(&store);
            store.conn().execute_batch("CREATE TRIGGER fail_activation BEFORE UPDATE ON periodic_source BEGIN SELECT RAISE(ABORT,'synthetic activation failure'); END;").unwrap();
            assert!(
                store
                    .source_activate_pricing(&d, Some(0.4), "EUR", 3 * H + 1)
                    .is_err()
            );
            assert_eq!(all_tables(&store), before);
            store
                .conn()
                .execute_batch("DROP TRIGGER fail_activation")
                .unwrap();
            for (ts, kwh, now) in [
                (4 * H, 102.0, 5 * H),
                (6 * H, 103.0, 6 * H),
                (7 * H, 104.0, 7 * H),
            ] {
                store
                    .source_update_pricing(
                        &d,
                        Ok(descriptor()),
                        Some(Reading { kwh, ts }),
                        PriceRequest::new(Some(0.4), "EUR").unwrap(),
                        now,
                    )
                    .unwrap();
            }
            let known = known_balance(&store, &d);
            close(known.consumed_kwh, 2.0);
            close(known.cost.unwrap(), 0.6);
            let row = dto(&store, &d, 7 * H);
            assert_eq!(row["pricing"]["applied_at"], 6 * H);
            assert!(window(&row)["cost"].is_null());
        }

        #[test]
        fn source_pricing_removal_restore_and_currency_return_keep_bridges_unknown() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
            activate(&store, &d, None, "EUR", 3 * H + 1);
            activate(&store, &d, Some(0.2), "EUR", 3 * H + 2);
            sample(&store, &d, 4 * H, 102.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 5 * H, 103.0, Some(0.2), "EUR").unwrap();
            activate(&store, &d, Some(0.2), "USD", 5 * H + 1);
            sample(&store, &d, 6 * H, 104.0, Some(0.2), "USD").unwrap();
            activate(&store, &d, Some(0.2), "EUR", 6 * H + 1);
            sample(&store, &d, 7 * H, 105.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 8 * H, 106.0, Some(0.2), "EUR").unwrap();
            let known = known_balance(&store, &d);
            close(known.consumed_kwh, 3.0);
            close(known.cost.unwrap(), 0.6);
            let row = dto(&store, &d, 8 * H);
            close(window(&row)["kwh"].as_f64().unwrap(), 6.0);
            assert!(window(&row)["cost"].is_null());
            assert_eq!(row["pricing"]["currency"], "EUR");
            assert_eq!(row["pricing"]["applied_at"], 7 * H);
        }

        #[test]
        fn source_pricing_invalid_currency_is_bounded_without_halting_energy() {
            for currency in [String::new(), "X".repeat(4096), "EUR\n".into()] {
                let store = Store::memory();
                let d = declaration("day", Cycle::Day);
                activate(&store, &d, Some(0.2), &currency, H);
                sample(&store, &d, 2 * H, 100.0, Some(0.2), &currency).unwrap();
                sample(&store, &d, 3 * H, 101.0, Some(0.2), &currency).unwrap();
                let row = dto(&store, &d, 3 * H);
                assert_eq!(row["status"], "ready");
                assert_eq!(row["pricing"]["status"], "invalid_currency");
                close(window(&row)["kwh"].as_f64().unwrap(), 1.0);
                assert!(window(&row)["cost"].is_null());
                assert!(checkpoint_json(&store, &d).to_string().len() < 2048);
            }
        }

        #[test]
        fn source_pricing_checkpoint_and_state_byte_limits_are_not_overflow() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(1e308), "EUR", H);
            let before = all_tables(&store);
            let mut huge = descriptor();
            huge.model = Some("x".repeat(MAX_CHECKPOINT_BYTES));
            assert!(matches!(
                store.source_update_pricing(
                    &d,
                    Ok(huge),
                    Some(Reading {
                        ts: 2 * H,
                        kwh: 100.0
                    }),
                    PriceRequest::new(Some(1e308), "EUR").unwrap(),
                    2 * H
                ),
                Err(EnergyError::Periodic(Rejected::Limit))
            ));
            assert_eq!(all_tables(&store), before);
            sample(&store, &d, 2 * H, 100.0, Some(1e308), "EUR").unwrap();
            let text: String = store
                .conn()
                .query_row(
                    "SELECT state FROM periodic_state WHERE meter=?1",
                    [&d.definition.id],
                    |r| r.get(0),
                )
                .unwrap();
            let mut state: Json = serde_json::from_str(&text).unwrap();
            state["unused_padding"] = json!("x".repeat(MAX_REDUCER_BYTES));
            store
                .conn()
                .execute(
                    "UPDATE periodic_state SET state=?1 WHERE meter=?2",
                    params![state.to_string(), d.definition.id],
                )
                .unwrap();
            let before = all_tables(&store);
            assert!(matches!(
                sample(&store, &d, 3 * H, 102.0, Some(1e308), "EUR"),
                Err(EnergyError::Periodic(Rejected::Limit))
            ));
            assert_eq!(all_tables(&store), before);
        }

        #[test]
        fn source_pricing_pending_tariff_limit_cannot_select_the_unknown_fallback() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
            let text: String = store
                .conn()
                .query_row(
                    "SELECT state FROM periodic_state WHERE meter=?1",
                    [&d.definition.id],
                    |r| r.get(0),
                )
                .unwrap();
            let mut state: Json = serde_json::from_str(&text).unwrap();
            let tariff = json!([3*H,{"name":"configured","price_per_kwh":0.2}]);
            state["tariffs"] = Json::Array(vec![tariff; crate::periodic::MAX_TARIFF_CHANGES]);
            store
                .conn()
                .execute(
                    "UPDATE periodic_state SET state=?1 WHERE meter=?2",
                    params![state.to_string(), d.definition.id],
                )
                .unwrap();
            activate(&store, &d, Some(1e308), "EUR", 3 * H + 1);
            let before = all_tables(&store);
            assert!(matches!(
                sample(&store, &d, 4 * H, 102.0, Some(1e308), "EUR"),
                Err(EnergyError::Periodic(Rejected::Limit))
            ));
            assert_eq!(all_tables(&store), before);
        }

        #[test]
        fn source_pricing_physical_sum_error_is_never_a_monetary_fallback() {
            let store = Store::memory();
            let mut d = declaration("day", Cycle::Day);
            d.max_power_kw = Some(1e308);
            activate(&store, &d, Some(1e308), "EUR", H);
            sample(&store, &d, 2 * H, 0.0, Some(1e308), "EUR").unwrap();
            let cycle = periodic::load(&store.conn(), &d.definition)
                .unwrap()
                .unwrap()
                .snapshot
                .cycle_start;
            // Synthetic finite acquired balance. The next physical addition,
            // as well as its price product, overflows: physical refusal wins.
            store.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,'configured',?3,0,1,0)",params![d.definition.id,i64::try_from(cycle).unwrap(),1e308]).unwrap();
            let before = all_tables(&store);
            assert!(matches!(
                sample(&store, &d, 3 * H, 1e308, Some(1e308), "EUR"),
                Err(EnergyError::Periodic(Rejected::InvalidInput))
            ));
            assert_eq!(all_tables(&store), before);
        }

        #[test]
        fn source_pricing_corrupt_acquired_cost_is_integrity_not_new_overflow() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
            store
                .conn()
                .execute(
                    "UPDATE periodic_balance SET cost=?1 WHERE meter=?2 AND tariff='configured'",
                    params![f64::INFINITY, d.definition.id],
                )
                .unwrap();
            let row = dto(&store, &d, 3 * H);
            close(window(&row)["kwh"].as_f64().unwrap(), 1.0);
            assert!(window(&row)["cost"].is_null());
            assert_eq!(row["pricing"]["status"], "integrity_error");
            let before = all_tables(&store);
            assert!(matches!(
                sample(&store, &d, 4 * H, 102.0, Some(0.2), "EUR"),
                Err(EnergyError::Periodic(Rejected::InvalidInput))
            ));
            assert_eq!(all_tables(&store), before);
            assert!(known_balance(&store, &d).cost.unwrap().is_infinite());
        }

        #[test]
        fn source_pricing_sql_failure_during_overflow_fallback_is_not_swallowed() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(1e308), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(1e308), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(1e308), "EUR").unwrap();
            let acquired = known_balance(&store, &d);
            let before = all_tables(&store);
            store.conn().execute_batch("CREATE TRIGGER fail_unknown BEFORE INSERT ON periodic_balance WHEN NEW.tariff='' BEGIN SELECT RAISE(ABORT,'synthetic unknown write failure'); END;").unwrap();
            assert!(matches!(
                sample(&store, &d, 4 * H, 103.0, Some(1e308), "EUR"),
                Err(EnergyError::Sql(_))
            ));
            assert_eq!(all_tables(&store), before);
            store
                .conn()
                .execute_batch("DROP TRIGGER fail_unknown")
                .unwrap();
            sample(&store, &d, 4 * H, 103.0, Some(1e308), "EUR").unwrap();
            assert_eq!(known_balance(&store, &d), acquired);
            let row = dto(&store, &d, 4 * H);
            close(window(&row)["kwh"].as_f64().unwrap(), 3.0);
            assert_eq!(row["pricing"]["status"], "overflow");
        }

        #[test]
        fn source_pricing_dormant_entries_keep_the_shared_identity_quota() {
            let store = Store::memory();
            for index in 0..MAX_METERS {
                activate(
                    &store,
                    &declaration(&format!("p{index}"), Cycle::Day),
                    None,
                    "EUR",
                    H,
                );
            }
            let before = all_tables(&store);
            assert!(matches!(
                store.source_activate_pricing(
                    &declaration("overflow", Cycle::Day),
                    Some(0.2),
                    "EUR",
                    H
                ),
                Err(EnergyError::Periodic(Rejected::Limit))
            ));
            assert_eq!(all_tables(&store), before);
            assert_eq!(count(&store.conn()).unwrap(), 128);
        }

        #[test]
        fn source_pricing_null_invalid_and_inconsistent_metadata_fail_closed() {
            let store = Store::memory();
            let d = declaration("day", Cycle::Day);
            activate(&store, &d, Some(0.2), "EUR", H);
            sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
            sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
            let base = checkpoint_json(&store, &d);
            let mut negative = base.clone();
            negative["pricing"]["desired"]["price"] = json!(-1.0);
            let mut inconsistent = base.clone();
            inconsistent["pricing"]["desired"]["price"] = json!(0.3);
            inconsistent["pricing"]["applied"] = json!(0.3);
            let mut missing = base.clone();
            missing["pricing"] = Json::Null;
            for invalid in [missing, negative, inconsistent] {
                store
                    .conn()
                    .execute(
                        "UPDATE periodic_source SET checkpoint=?1 WHERE meter=?2",
                        params![invalid.to_string(), d.definition.id],
                    )
                    .unwrap();
                let before = all_tables(&store);
                assert!(
                    store
                        .source_activate_pricing(&d, Some(0.2), "EUR", 4 * H)
                        .is_err()
                );
                assert!(sample(&store, &d, 4 * H, 102.0, Some(0.2), "EUR").is_err());
                assert_eq!(all_tables(&store), before);
            }
        }

        #[test]
        fn source_pricing_oversized_or_embedded_nul_compartment_is_never_known() {
            for name in ["configured\0foreign".to_owned(), "configured".repeat(1024)] {
                let store = Store::memory();
                let d = declaration("day", Cycle::Day);
                activate(&store, &d, Some(0.2), "EUR", H);
                sample(&store, &d, 2 * H, 100.0, Some(0.2), "EUR").unwrap();
                sample(&store, &d, 3 * H, 101.0, Some(0.2), "EUR").unwrap();
                let cycle = known_balance(&store, &d).cycle_start;
                store.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,?3,1,0,0.2,0)",params![d.definition.id,i64::try_from(cycle).unwrap(),name]).unwrap();
                let row = dto(&store, &d, 3 * H);
                assert!(row["current"]["kwh"].is_null());
                assert_eq!(row["pricing"]["status"], "integrity_error");
                let before = all_tables(&store);
                assert!(sample(&store, &d, 4 * H, 102.0, Some(0.2), "EUR").is_err());
                assert_eq!(all_tables(&store), before);
            }
        }
    }
}
