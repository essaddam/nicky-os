//! Owned operations borrow the same transaction as the reducer and checkpoint.
use super::{
    ADJUSTED, Change, Checkpoint, Connection, Declaration, Definition, EnergyError, Input,
    MAX_FRAGMENTS, OwnedBalance, PARTIAL, PriceRequest, Reading, Rejected, SamplePlan, Source,
    State, Store, Totals, adjusted_physical, compartments, enrolled, load, monetary_overflow,
    params, periodic, pricing_matches, report, same_index, sample_plan, save, step, stored_cost,
    sync_pricing, totals,
};
use crate::meter::Tracker;
use crate::periodic_operations::{
    Compartment, ControlBalance, ControlView, OperationReceipt, OperationRecord, OperationRequest,
    Operations, ResetCandidate,
};
use crate::periodic_source::Observation;

fn invalid() -> EnergyError {
    Rejected::InvalidInput.into()
}

fn valid_rows(rows: &[OwnedBalance]) -> Result<Totals, EnergyError> {
    let sum = totals(rows)?;
    if rows.iter().any(|row| !stored_cost(row)) || !sum.known_cost.is_finite() {
        return Err(invalid());
    }
    Ok(sum)
}

/// Only observed cycles are visited; empty days never become zero balances.
fn mark_partial(
    conn: &Connection,
    definition: &Definition,
    from: u64,
    to: u64,
) -> Result<(), EnergyError> {
    if from > to {
        return Err(invalid());
    }
    let tz = definition.zone()?;
    let first = report::floor(from, step(definition.cycle), &tz)?;
    let last = report::floor(to, step(definition.cycle), &tz)?;
    let cycles = {
        let mut stmt = conn.prepare("SELECT DISTINCT cycle FROM periodic_balance WHERE meter=?1 AND cycle>=?2 AND cycle<=?3 ORDER BY cycle LIMIT 513")?;
        let mapped = stmt.query_map(
            params![
                definition.id,
                i64::try_from(first).map_err(|_| Rejected::InvalidInput)?,
                i64::try_from(last).map_err(|_| Rejected::InvalidInput)?
            ],
            |r| r.get::<_, i64>(0),
        )?;
        mapped.collect::<Result<Vec<_>, _>>()?
    };
    if cycles.len() > MAX_FRAGMENTS {
        return Err(Rejected::Limit.into());
    }
    for cycle in cycles {
        let cycle = u64::try_from(cycle).map_err(|_| Rejected::InvalidInput)?;
        let rows = compartments(conn, definition, cycle)?.ok_or(Rejected::InvalidInput)?;
        valid_rows(&rows)?;
        conn.execute(
            "UPDATE periodic_balance SET quality=quality|?3 WHERE meter=?1 AND cycle=?2",
            params![
                definition.id,
                i64::try_from(cycle).map_err(|_| Rejected::InvalidInput)?,
                PARTIAL
            ],
        )?;
    }
    Ok(())
}

fn recover(
    checkpoint: &Checkpoint,
    request: &OperationRequest,
) -> Result<Option<OperationReceipt>, EnergyError> {
    let Some(operations) = &checkpoint.operations else {
        return Ok(None);
    };
    let record = if let Some((_, sequence, _, _)) = request.delivery() {
        operations.delivery.as_ref().filter(|r| {
            r.request
                .delivery()
                .is_some_and(|(_, was, _, _)| was == sequence)
        })
    } else if let Some((id, revision)) = request.control() {
        operations.control.as_ref().filter(|r| {
            r.request
                .control()
                .is_some_and(|(was, old)| was == id && old == revision)
        })
    } else {
        None
    };
    if let Some(record) = record {
        if record.request != *request {
            return Err(Rejected::SequenceConflict.into());
        }
        let mut receipt = record.receipt.clone();
        receipt.duplicate = true;
        return Ok(Some(receipt));
    }
    Ok(None)
}

fn identity(
    checkpoint: &Checkpoint,
    declaration: &Declaration,
    request: &OperationRequest,
) -> Result<(), EnergyError> {
    if checkpoint.declaration != *declaration {
        return Err(Rejected::DefinitionChanged.into());
    }
    if let Some((producer, _, _, _)) = request.delivery()
        && (declaration.definition.source != Source::Delta
            || declaration.producer.as_deref() != Some(producer))
    {
        return Err(Rejected::DefinitionChanged.into());
    }
    if matches!(request, OperationRequest::Reset { .. })
        && declaration.definition.source != Source::Cumulative
    {
        return Err(invalid());
    }
    Ok(())
}

fn plan_state(
    checkpoint: &Checkpoint,
    durable: Option<&State>,
    ts: u64,
) -> Result<SamplePlan, EnergyError> {
    let definition = &checkpoint.declaration.definition;
    let state = if let Some(state) = durable {
        state.clone()
    } else {
        State::new(
            definition,
            &Input {
                sequence: 1,
                ts,
                change: Change::Advance,
            },
            &definition.zone()?,
        )?
    };
    Ok(SamplePlan {
        state,
        inputs: Vec::with_capacity(3),
        changes: Vec::new(),
        pricing: checkpoint.pricing.clone(),
    })
}

fn reset_plan(
    checkpoint: &mut Checkpoint,
    durable: Option<&State>,
    candidate: &ResetCandidate,
    accept_replacement: bool,
    observation: Option<&Observation>,
    now: u64,
) -> Result<SamplePlan, EnergyError> {
    let observation = observation.filter(|o| o.available).ok_or_else(invalid)?;
    let descriptor = observation.descriptor.as_ref().map_err(|_| invalid())?;
    let reading = observation.sample.ok_or_else(invalid)?;
    if *descriptor != candidate.descriptor
        || reading.ts != candidate.ts
        || !same_index(reading.kwh, candidate.kwh)
    {
        return Err(Rejected::SequenceConflict.into());
    }
    if reading.ts > now
        || reading.ts <= checkpoint.activated_at
        || durable.is_some_and(|s| reading.ts < s.snapshot.ts)
        || checkpoint.last_seen.is_some_and(|r| reading.ts < r.ts)
    {
        return Err(Rejected::OutOfOrder.into());
    }
    if checkpoint
        .descriptor
        .as_ref()
        .is_some_and(|old| old != descriptor)
        && !accept_replacement
    {
        return Err(Rejected::DefinitionChanged.into());
    }
    let mut plan = plan_state(checkpoint, durable, reading.ts)?;
    plan.append(
        reading.ts,
        Change::Reset { kwh: reading.kwh },
        &checkpoint.declaration.definition.zone()?,
    )?;
    checkpoint.descriptor = Some(descriptor.clone());
    checkpoint.tracker = Some(Tracker::new(reading));
    checkpoint.last_seen = Some(reading);
    checkpoint.first_anchor.get_or_insert(reading.ts);
    checkpoint.halted = false;
    Ok(plan)
}

fn correction_plan(
    checkpoint: &Checkpoint,
    durable: Option<&State>,
    request: &OperationRequest,
    conn: &Connection,
) -> Result<SamplePlan, EnergyError> {
    let OperationRequest::Correction {
        cycle_start,
        bucket,
        delta_kwh,
        delta_cost,
        currency,
        ..
    } = request
    else {
        return Err(invalid());
    };
    let state = durable.ok_or(Rejected::UnknownBalance)?;
    let definition = &checkpoint.declaration.definition;
    let tz = definition.zone()?;
    if *cycle_start > state.snapshot.ts
        || report::floor(*cycle_start, step(definition.cycle), &tz)? != *cycle_start
    {
        return Err(invalid());
    }
    // P1: validate under the OLD checkpoint version and flags. Do not mark a
    // corrupt configured NULL/old correction as an intentional unknown.
    let mut rows = compartments(conn, definition, *cycle_start)?.ok_or(Rejected::InvalidInput)?;
    valid_rows(&rows)?;
    let old = load(conn, &definition.id)?.ok_or(Rejected::InvalidInput)?;
    if rows.iter().any(|row| row.tariff.is_some())
        && old
            .pricing
            .as_ref()
            .is_none_or(|p| p.registry_currency.is_none())
    {
        return Err(invalid());
    }
    let index = rows
        .iter()
        .position(|r| r.tariff.as_deref().unwrap_or("") == bucket.name())
        .ok_or(Rejected::UnknownBalance)?;
    if *bucket == Compartment::Unpriced && (delta_cost.is_some() || currency.is_some()) {
        return Err(invalid());
    }
    let registry = old
        .pricing
        .as_ref()
        .and_then(|p| p.registry_currency.as_deref());
    if (delta_cost.is_some() && currency.as_deref() != registry)
        || currency.as_deref().is_some_and(|c| Some(c) != registry)
        || (delta_cost.is_some() && registry.is_none())
    {
        return Err(EnergyError::Invalid("periodic.currency_mismatch".into()));
    }
    rows[index].balance.correction_kwh += *delta_kwh;
    rows[index].balance.cost = rows[index].cost.zip(*delta_cost).map(|(a, b)| a + b);
    rows[index].quality |= ADJUSTED;
    if !adjusted_physical(&rows[index]) {
        return Err(invalid());
    }
    valid_rows(&rows)?; // P3: each component AND aggregate, before any SQL effect.
    let mut plan = plan_state(checkpoint, Some(state), state.snapshot.ts)?;
    plan.append(
        state.snapshot.ts,
        Change::Correction {
            cycle_start: *cycle_start,
            tariff: (bucket.name() != "").then(|| bucket.name().into()),
            kwh: *delta_kwh,
            cost: *delta_cost,
        },
        &tz,
    )?;
    Ok(plan)
}

fn delta_plan(
    checkpoint: &mut Checkpoint,
    durable: Option<&State>,
    request: &OperationRequest,
    conn: &Connection,
    now: u64,
) -> Result<SamplePlan, EnergyError> {
    if checkpoint.halted {
        return Err(Rejected::DefinitionChanged.into());
    }
    let (_, sequence, ts, value) = request.delivery().ok_or_else(invalid)?;
    let last = checkpoint
        .operations
        .as_ref()
        .and_then(|o| o.delivery.as_ref())
        .and_then(|r| r.request.delivery().map(|(_, n, _, _)| n))
        .unwrap_or(0);
    if sequence <= last {
        return Err(Rejected::OutOfOrder.into());
    }
    if last.checked_add(1) != Some(sequence) {
        return Err(Rejected::SequenceGap.into());
    }
    if ts > now || ts <= checkpoint.activated_at || durable.is_some_and(|s| ts < s.snapshot.ts) {
        return Err(Rejected::OutOfOrder.into());
    }
    if let Some(kwh) = value {
        checkpoint.first_anchor.get_or_insert(ts);
        checkpoint.last_seen = Some(Reading { kwh, ts });
        let mut plan = sample_plan(checkpoint, durable, Reading { kwh, ts }, false)?;
        if monetary_overflow(conn, &checkpoint.declaration.definition, &plan)? {
            plan = sample_plan(checkpoint, durable, Reading { kwh, ts }, true)?;
            if monetary_overflow(conn, &checkpoint.declaration.definition, &plan)? {
                return Err(invalid());
            }
        }
        Ok(plan)
    } else {
        let mut plan = plan_state(checkpoint, durable, ts)?;
        plan.append(ts, Change::Gap, &checkpoint.declaration.definition.zone()?)?;
        Ok(plan)
    }
}

impl Store {
    pub(crate) fn source_operation(
        &self,
        declaration: &Declaration,
        request: &OperationRequest,
        observation: Option<&Observation>,
        price: PriceRequest,
        now: u64,
    ) -> Result<OperationReceipt, EnergyError> {
        request.check()?;
        let receipt = self.source_transaction(|conn| {
            if let Some((producer, _, _, _)) = request.delivery()
                && (declaration.definition.source != Source::Delta || declaration.producer.as_deref() != Some(producer)) {
                    return Err(Rejected::DefinitionChanged.into());
                }
            if matches!(request, OperationRequest::Reset { .. }) && declaration.definition.source != Source::Cumulative {
                return Err(invalid());
            }
            let Some(mut checkpoint) = load(conn, &declaration.definition.id)? else {
                // Recover a failed startup enrollment without acknowledging or
                // backfilling a quantity. GET can now disclose the new boundary.
                let mut checkpoint = enrolled(conn, declaration, now)?;
                sync_pricing(&mut checkpoint, None, price, now)?;
                save(conn, &checkpoint)?;
                return Ok(None);
            };
            identity(&checkpoint, declaration, request)?;
            let definition = declaration.definition.clone();
            let durable = periodic::load(conn, &definition)?;
            pricing_matches(&checkpoint, durable.as_ref())?;
            // P2: no mutable clock, reset candidate or new intention before this.
            if let Some(receipt) = recover(&checkpoint, request)? { return Ok(Some(receipt)); }
            if let Some((_, expected)) = request.control() {
                let revision = checkpoint.operations.as_ref().map_or(0, |o| o.revision);
                if expected != revision { return Err(Rejected::SequenceConflict.into()); }
            }
            sync_pricing(&mut checkpoint, durable.as_ref(), price, now)?;
            let plan = match request {
                OperationRequest::DeltaSample { .. } | OperationRequest::DeltaGap { .. } => delta_plan(&mut checkpoint, durable.as_ref(), request, conn, now)?,
                OperationRequest::Reset { candidate, accept_replacement, .. } => reset_plan(&mut checkpoint, durable.as_ref(), candidate, *accept_replacement, observation, now)?,
                OperationRequest::Correction { .. } => correction_plan(&checkpoint, durable.as_ref(), request, conn)?,
            };
            checkpoint.pricing = plan.pricing;
            let operations = checkpoint.operations.get_or_insert_with(Operations::default);
            if request.control().is_some() { operations.revision = operations.revision.checked_add(1).filter(|n| i64::try_from(*n).is_ok()).ok_or(Rejected::Limit)?; }
            let receipt = OperationReceipt { duplicate: false, state: plan.state.snapshot.clone(),
                control_revision: operations.revision, delivery_sequence: request.delivery().map(|(_, n, _, _)| n) };
            let record = OperationRecord { request: request.clone(), receipt: receipt.clone() };
            let mut close_gap = None;
            if let Some((_, _, ts, value)) = request.delivery() {
                if value.is_none() { operations.gap_since.get_or_insert(ts); }
                else { close_gap = operations.gap_since.take().map(|from| (from, ts)); }
                operations.delivery = Some(record);
            } else { operations.control = Some(record); }
            save(conn, &checkpoint)?;
            for input in &plan.inputs { periodic::apply(conn, &definition, input)?; }
            match request {
                OperationRequest::Correction { cycle_start, bucket, .. } => {
                    conn.execute("UPDATE periodic_balance SET quality=quality|?4 WHERE meter=?1 AND cycle=?2 AND tariff=?3",
                        params![definition.id, i64::try_from(*cycle_start).map_err(|_| Rejected::InvalidInput)?, bucket.name(), ADJUSTED])?;
                }
                OperationRequest::Reset { candidate, .. } => {
                    if let Some(state) = &durable { mark_partial(conn, &definition, state.snapshot.ts, candidate.ts)?; }
                }
                OperationRequest::DeltaGap { ts, .. } => mark_partial(conn, &definition, *ts, *ts)?,
                OperationRequest::DeltaSample { .. } => {},
            }
            if let Some((from, to)) = close_gap { mark_partial(conn, &definition, from, to)?; }
            Ok(Some(receipt))
        })?;
        receipt.ok_or_else(|| EnergyError::Invalid("periodic.awaiting_first_observation".into()))
    }

    pub(crate) fn source_control(
        &self,
        declaration: &Declaration,
        observation: Option<&Observation>,
        cycle: Option<u64>,
    ) -> Result<ControlView, EnergyError> {
        let conn = self.sqlite()?.conn();
        let checkpoint = load(&conn, &declaration.definition.id)?
            .ok_or_else(|| EnergyError::Invalid("periodic.not_activated".into()))?;
        if checkpoint.declaration != *declaration {
            return Err(Rejected::DefinitionChanged.into());
        }
        let definition = &checkpoint.declaration.definition;
        let state = periodic::load(&conn, definition)?;
        pricing_matches(&checkpoint, state.as_ref())?;
        let operations = checkpoint.operations.clone().unwrap_or_default();
        let last = operations
            .delivery
            .as_ref()
            .and_then(|r| r.request.delivery().map(|(_, n, _, _)| n));
        let reset_candidate = if definition.source == Source::Cumulative {
            observation.filter(|o| o.available).and_then(|o| {
                Some(ResetCandidate {
                    descriptor: o.descriptor.as_ref().ok()?.clone(),
                    ts: o.sample?.ts,
                    kwh: o.sample?.kwh,
                })
            })
        } else {
            None
        };
        let balances = cycle
            .map(|cycle| -> Result<Vec<ControlBalance>, EnergyError> {
                let tz = definition.zone()?;
                if i64::try_from(cycle).is_err()
                    || report::floor(cycle, step(definition.cycle), &tz)? != cycle
                {
                    return Err(invalid());
                }
                let end = report::next(cycle, step(definition.cycle), &tz)?;
                let rows = compartments(&conn, definition, cycle)?.ok_or(Rejected::InvalidInput)?;
                valid_rows(&rows)?;
                Ok(rows
                    .iter()
                    .map(|r| ControlBalance {
                        cycle_start: cycle,
                        bucket: if r.tariff.is_none() {
                            Compartment::Unpriced
                        } else {
                            Compartment::Configured
                        },
                        consumed_kwh: r.consumed_kwh,
                        correction_kwh: r.correction_kwh,
                        kwh: r.consumed_kwh + r.correction_kwh,
                        cost: if r.tariff.is_none() { None } else { r.cost },
                        adjusted: r.quality & ADJUSTED != 0,
                        partial: r.quality & PARTIAL != 0
                            || checkpoint.first_anchor.is_none_or(|a| a >= cycle)
                            || operations.gap_since.is_some_and(|at| at < end),
                    })
                    .collect())
            })
            .transpose()?;
        Ok(ControlView {
            id: definition.id.clone(),
            source: definition.source,
            activated_at: checkpoint.activated_at,
            halted: checkpoint.halted,
            control_revision: operations.revision,
            delivery_sequence: last,
            next_delivery_sequence: (definition.source == Source::Delta)
                .then(|| {
                    last.unwrap_or(0)
                        .checked_add(1)
                        .filter(|n| i64::try_from(*n).is_ok())
                })
                .flatten(),
            last_delivery: operations.delivery,
            last_control: operations.control,
            state: state.map(|s| s.snapshot),
            currency: checkpoint
                .pricing
                .as_ref()
                .and_then(|p| p.registry_currency.clone()),
            reset_candidate,
            balances,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::source_window;
    use super::*;
    use crate::periodic::{Basis, Cycle};
    use crate::periodic_source::{Descriptor, Pricing, Window};
    use serde_json::json;

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct LegacyCheckpoint {
        declaration: Declaration,
        activated_at: u64,
        descriptor: Option<Descriptor>,
        tracker: Option<Tracker>,
        last_seen: Option<Reading>,
        first_anchor: Option<u64>,
        halted: bool,
        pricing: Option<Pricing>,
    }

    const T: u64 = 1_800_000_000_000;
    const H: u64 = 3_600_000;
    const DAY: u64 = 24 * H;
    fn declaration(delta: bool) -> Declaration {
        Declaration {
            definition: Definition {
                id: "owned".into(),
                cycle: Cycle::Day,
                timezone: "UTC".into(),
                source: if delta {
                    Source::Delta
                } else {
                    Source::Cumulative
                },
                basis: Basis::Measured,
            },
            meter: (!delta).then(|| "index".into()),
            point: (!delta).then(|| "synthetic:meter/index".into()),
            max_power_kw: (!delta).then_some(36.0),
            producer: delta.then(|| "synthetic_source".into()),
            normalization: if delta {
                "explicit-seq-v1"
            } else {
                "tracker-v1/never/unfiltered"
            }
            .into(),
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
    fn price(value: Option<f64>) -> PriceRequest {
        PriceRequest::new(value, "EUR").unwrap()
    }
    fn request(value: serde_json::Value) -> OperationRequest {
        serde_json::from_value(value).unwrap()
    }
    fn delta(sequence: u64, ts: u64, value: Option<f64>) -> OperationRequest {
        if let Some(kwh) = value {
            request(
                json!({"kind":"delta_sample","producer":"synthetic_source","delivery_sequence":sequence,"ts":ts,"kwh":kwh}),
            )
        } else {
            request(
                json!({"kind":"delta_gap","producer":"synthetic_source","delivery_sequence":sequence,"ts":ts}),
            )
        }
    }
    fn cycle(d: &Declaration, ts: u64) -> u64 {
        report::floor(ts, step(d.definition.cycle), &d.definition.zone().unwrap()).unwrap()
    }
    fn setup(delta: bool, value: Option<f64>) -> (Store, Declaration) {
        let store = Store::memory();
        let d = declaration(delta);
        store.source_activate_pricing(&d, value, "EUR", T).unwrap();
        (store, d)
    }
    fn sample(store: &Store, d: &Declaration, ts: u64, value: f64) {
        store
            .source_update_pricing(
                d,
                Ok(descriptor()),
                Some(Reading { ts, kwh: value }),
                price(Some(0.2)),
                ts,
            )
            .unwrap();
    }
    fn measured() -> (Store, Declaration, u64) {
        let (store, d) = setup(false, Some(0.2));
        sample(&store, &d, T + 1000, 100.0);
        sample(&store, &d, T + H, 100.5);
        let at = cycle(&d, T + H);
        (store, d, at)
    }
    fn correction(revision: u64, at: u64, kwh: f64, cost: Option<f64>) -> OperationRequest {
        request(
            json!({"kind":"correction","request_id":format!("adjust_{revision}"),"expected_revision":revision,
            "cycle_start":at,"bucket":"configured","delta_kwh":kwh,"delta_cost":cost,"currency":"EUR"}),
        )
    }
    type StoreSnapshot = (String, String, Vec<BalanceRow>);
    type BalanceRow = (i64, String, f64, f64, Option<f64>, i64);
    fn snapshot(store: &Store, d: &Declaration) -> StoreSnapshot {
        let conn = store.conn();
        let id = &d.definition.id;
        let cp = conn
            .query_row(
                "SELECT checkpoint FROM periodic_source WHERE meter=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        let state = conn
            .query_row(
                "SELECT state FROM periodic_state WHERE meter=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        let mut stmt=conn.prepare("SELECT cycle,tariff,consumed,correction,cost,quality FROM periodic_balance WHERE meter=?1 ORDER BY cycle,tariff").unwrap();
        let rows = stmt
            .query_map([id], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        (cp, state, rows)
    }
    fn owned_window(store: &Store, d: &Declaration, at: u64) -> Window {
        let conn = store.conn();
        let cp = load(&conn, &d.definition.id).unwrap().unwrap();
        source_window(&conn, &cp, at, at + DAY).unwrap()
    }
    fn operate(
        store: &Store,
        d: &Declaration,
        r: &OperationRequest,
    ) -> Result<OperationReceipt, EnergyError> {
        store.source_operation(d, r, None, price(Some(0.2)), T + 100 * DAY)
    }

    #[test]
    fn owned_periodic_delivery_is_contiguous_not_timestamp_deduplication() {
        let (s, d) = setup(true, None);
        let one = delta(1, T + 1000, Some(0.3));
        let two = delta(2, T + 1000, Some(0.2));
        s.source_operation(&d, &one, None, price(None), T + 1000)
            .unwrap();
        s.source_operation(&d, &two, None, price(None), T + 1000)
            .unwrap();
        let before = snapshot(&s, &d);
        assert!(
            s.source_operation(&d, &two, None, price(None), 1)
                .unwrap()
                .duplicate,
            "P2: clock rollback does not invalidate a durable retry"
        );
        assert!(
            s.source_operation(
                &d,
                &delta(2, T + 1000, Some(0.7)),
                None,
                price(None),
                T + 1000
            )
            .is_err()
        );
        assert!(
            s.source_operation(
                &d,
                &delta(4, T + 1001, Some(0.7)),
                None,
                price(None),
                T + 1001
            )
            .is_err()
        );
        assert!(
            s.source_operation(&d, &one, None, price(None), T + 1001)
                .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
        assert_eq!(
            s.source_info(&d, "D", T + H).current.unwrap().kwh,
            Some(0.5)
        );
        let bad = delta(3, T + H, Some(0.1));
        assert!(
            s.source_operation(&d, &bad, None, price(None), T + 1000)
                .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
    }

    #[test]
    fn owned_periodic_gap_first_quantity_tariff_and_partial_quality_are_distinct() {
        let (s, d) = setup(true, Some(0.2));
        operate(&s, &d, &delta(1, T + 1000, None)).unwrap();
        assert!(s.source_info(&d, "D", T + H).current.unwrap().kwh.is_none());
        assert_eq!(
            load(&s.conn(), &d.definition.id)
                .unwrap()
                .unwrap()
                .pricing
                .unwrap()
                .info()
                .status,
            "pending"
        );
        operate(&s, &d, &delta(2, T + 2000, Some(0.4))).unwrap();
        operate(&s, &d, &delta(3, T + 3000, Some(0.5))).unwrap();
        let window = s.source_info(&d, "D", T + H).current.unwrap();
        assert_eq!(window.kwh, Some(0.9));
        assert!(window.partial);
        assert!(!window.allocation_estimated);
        assert_eq!(window.cost_status, "unknown");
        assert!(!window.adjusted);
        let at = cycle(&d, T + 3000);
        let view = s.source_control(&d, None, Some(at)).unwrap();
        assert_eq!(view.balances.unwrap().len(), 2);
        assert_eq!(view.state.unwrap().gaps, 1);
    }

    #[test]
    fn owned_periodic_control_and_delivery_receipts_do_not_replace_each_other() {
        let (s, d) = setup(true, Some(0.2));
        operate(&s, &d, &delta(1, T + 1000, Some(0.3))).unwrap();
        let next = delta(2, T + 2000, Some(0.5));
        operate(&s, &d, &next).unwrap();
        let control = correction(0, cycle(&d, T + 2000), -0.1, Some(-0.02));
        let receipt = operate(&s, &d, &control).unwrap();
        assert!(operate(&s, &d, &next).unwrap().duplicate);
        operate(&s, &d, &delta(3, T + 3000, Some(0.2))).unwrap();
        let before = snapshot(&s, &d);
        let recovered = s
            .source_operation(&d, &control, None, price(Some(0.2)), 1)
            .unwrap();
        assert!(recovered.duplicate);
        assert_eq!(recovered.state, receipt.state);
        assert_eq!(snapshot(&s, &d), before);
        operate(&s, &d, &correction(1, cycle(&d, T + 2000), 0.1, Some(0.02))).unwrap();
        let before = snapshot(&s, &d);
        assert!(operate(&s, &d, &control).is_err());
        assert_eq!(snapshot(&s, &d), before);
    }

    #[test]
    fn owned_periodic_reset_recovers_rebase_and_retry_precedes_current_candidate() {
        let (s, d, at) = measured();
        for (i, kwh) in [50.0, 50.1, 50.2].into_iter().enumerate() {
            sample(&s, &d, T + 2 * H + u64::try_from(i).unwrap() * H, kwh);
        }
        assert!(load(&s.conn(), &d.definition.id).unwrap().unwrap().halted);
        let candidate = ResetCandidate {
            descriptor: descriptor(),
            ts: T + 4 * H,
            kwh: 50.2,
        };
        let request = OperationRequest::Reset {
            request_id: "reset_one".into(),
            expected_revision: 0,
            candidate: candidate.clone(),
            accept_replacement: false,
        };
        let observation = Observation {
            descriptor: Ok(descriptor()),
            available: true,
            sample: Some(Reading {
                ts: candidate.ts,
                kwh: candidate.kwh,
            }),
        };
        let receipt = s
            .source_operation(
                &d,
                &request,
                Some(&observation),
                price(Some(0.2)),
                T + 4 * H,
            )
            .unwrap();
        sample(&s, &d, T + 5 * H, 50.4);
        let before = snapshot(&s, &d);
        assert!(
            s.source_operation(&d, &request, None, price(Some(0.2)), 1)
                .unwrap()
                .duplicate
        );
        assert_eq!(snapshot(&s, &d), before);
        assert_eq!(receipt.state.resets, 1);
        let window = owned_window(&s, &d, at);
        assert!((window.kwh.unwrap() - 0.7).abs() < 1e-9);
        assert!(window.partial);
    }

    fn replacement_reset() -> (Descriptor, OperationRequest, Observation) {
        let replacement = Descriptor {
            model: Some("M2".into()),
            unit: "Wh".into(),
            factor: 0.001,
            ..descriptor()
        };
        let candidate = ResetCandidate {
            descriptor: replacement.clone(),
            ts: T + 2 * H,
            kwh: 50.0,
        };
        let reset = OperationRequest::Reset {
            request_id: "replace_capture".into(),
            expected_revision: 0,
            candidate: candidate.clone(),
            accept_replacement: true,
        };
        let current = Observation {
            descriptor: Ok(replacement.clone()),
            available: true,
            sample: Some(Reading {
                ts: candidate.ts,
                kwh: candidate.kwh,
            }),
        };
        (replacement, reset, current)
    }

    fn assert_current_replacement_suspends(
        store: &Store,
        declaration: &Declaration,
        fence: &crate::periodic_source::CaptureFence,
    ) {
        // A genuine new descriptor under the current fence still suspends.
        let changed = Observation {
            descriptor: Ok(descriptor()),
            available: true,
            sample: Some(Reading {
                ts: T + 4 * H,
                kwh: 100.6,
            }),
        };
        assert_eq!(
            store
                .source_update_captured(declaration, changed, price(Some(0.2)), fence, T + 4 * H)
                .unwrap(),
            "discontinuity"
        );
        assert!(
            load(&store.conn(), &declaration.definition.id)
                .unwrap()
                .unwrap()
                .halted
        );
    }

    #[test]
    fn owned_periodic_retained_capture_cannot_halt_a_completed_reset() {
        let (store, declaration, at) = measured();
        // This observation was captured before the owner reset, but its fanout
        // transaction has not started yet. Publication ACK is not ingestion.
        let fence = store
            .source_capture_fences(std::slice::from_ref(&declaration))
            .unwrap()
            .remove(0);
        let retained = Observation {
            descriptor: Ok(descriptor()),
            available: true,
            sample: Some(Reading {
                ts: T + H,
                kwh: 100.5,
            }),
        };
        let (replacement, reset, current) = replacement_reset();
        let receipt = store
            .source_operation(
                &declaration,
                &reset,
                Some(&current),
                price(Some(0.2)),
                T + 2 * H,
            )
            .unwrap();
        let before = snapshot(&store, &declaration);
        let ignored = store
            .source_update_captured(&declaration, retained, price(Some(0.2)), &fence, T + 3 * H)
            .unwrap();
        let invalid_retained = Observation {
            descriptor: Err("invalid_source"),
            available: false,
            sample: None,
        };
        store
            .source_update_captured(
                &declaration,
                invalid_retained,
                price(Some(0.2)),
                &fence,
                T + 3 * H,
            )
            .unwrap();
        let after_retained = snapshot(&store, &declaration);
        let fresh_fence = store
            .source_capture_fences(std::slice::from_ref(&declaration))
            .unwrap()
            .remove(0);
        let fresh_observation = Observation {
            descriptor: Ok(replacement),
            available: true,
            sample: Some(Reading {
                ts: T + 3 * H,
                kwh: 50.2,
            }),
        };
        let fresh = store
            .source_update_captured(
                &declaration,
                fresh_observation,
                price(Some(0.2)),
                &fresh_fence,
                T + 3 * H,
            )
            .unwrap();
        let before_retry = snapshot(&store, &declaration);
        let retry = store
            .source_operation(&declaration, &reset, None, price(Some(0.2)), 1)
            .unwrap();
        assert_eq!(
            after_retained, before,
            "retained pre-reset capture must not change checkpoint, reducer or balances"
        );
        assert_ne!(ignored, "discontinuity");
        assert_eq!(fresh, "ready");
        assert!((owned_window(&store, &declaration, at).kwh.unwrap() - 0.7).abs() < 1e-9);
        assert!(
            !load(&store.conn(), &declaration.definition.id)
                .unwrap()
                .unwrap()
                .halted
        );
        assert!(retry.duplicate);
        assert_eq!(retry.state, receipt.state);
        assert_eq!(snapshot(&store, &declaration), before_retry);
        assert_current_replacement_suspends(&store, &declaration, &fresh_fence);
    }

    #[test]
    fn owned_periodic_reset_replacement_is_explicit_and_stale_capture_refuses() {
        let (s, d, _) = measured();
        let mut changed = descriptor();
        changed.unit = "Wh".into();
        changed.factor = 0.001;
        let candidate = ResetCandidate {
            descriptor: changed.clone(),
            ts: T + 2 * H,
            kwh: 0.5,
        };
        let observation = Observation {
            descriptor: Ok(changed),
            available: true,
            sample: Some(Reading {
                ts: candidate.ts,
                kwh: candidate.kwh,
            }),
        };
        let mut r = OperationRequest::Reset {
            request_id: "replacement".into(),
            expected_revision: 0,
            candidate,
            accept_replacement: false,
        };
        let before = snapshot(&s, &d);
        assert!(
            s.source_operation(&d, &r, Some(&observation), price(Some(0.2)), T + 2 * H)
                .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
        if let OperationRequest::Reset {
            accept_replacement, ..
        } = &mut r
        {
            *accept_replacement = true;
        }
        s.source_operation(&d, &r, Some(&observation), price(Some(0.2)), T + 2 * H)
            .unwrap();
        let before = snapshot(&s, &d);
        let stale = OperationRequest::Reset {
            request_id: "stale".into(),
            expected_revision: 1,
            candidate: ResetCandidate {
                descriptor: descriptor(),
                ts: T + 1000,
                kwh: 100.0,
            },
            accept_replacement: true,
        };
        assert!(
            s.source_operation(&d, &stale, Some(&observation), price(Some(0.2)), T + 2 * H)
                .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
    }

    #[test]
    fn owned_periodic_signed_correction_keeps_raw_net_cost_and_unknown_separate() {
        let (s, d, at) = measured();
        operate(&s, &d, &correction(0, at, -0.1, Some(-0.02))).unwrap();
        operate(&s, &d, &correction(1, at, 0.2, Some(0.04))).unwrap();
        let mut window = owned_window(&s, &d, at);
        assert_eq!(window.consumed_kwh, Some(0.5));
        assert!((window.kwh.unwrap() - 0.6).abs() < 1e-9);
        assert!(window.adjusted);
        assert!((window.cost.unwrap() - 0.12).abs() < 1e-9);
        operate(&s, &d, &correction(2, at, 0.0, None)).unwrap();
        sample(&s, &d, T + 2 * H, 100.6);
        window = owned_window(&s, &d, at);
        assert!(window.cost.is_none());
        assert_eq!(window.cost_status, "unknown");
        assert!(window.kwh.is_some());
        let before = snapshot(&s, &d);
        assert!(operate(&s, &d, &correction(3, at, -10.0, Some(0.0))).is_err());
        assert_eq!(snapshot(&s, &d), before);
    }

    #[test]
    fn owned_periodic_p1_never_whitens_target_or_other_legacy_corruption() {
        for target in [true, false] {
            let (s, d, at) = measured();
            let corrupt = if target { at } else { at - DAY };
            if target {
                s.conn()
                    .execute(
                        "UPDATE periodic_balance SET cost=NULL WHERE meter=?1",
                        [&d.definition.id],
                    )
                    .unwrap();
            } else {
                s.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,'configured',1,0,NULL,0)",params![d.definition.id,i64::try_from(corrupt).unwrap()]).unwrap();
            }
            let before = snapshot(&s, &d);
            let r = operate(&s, &d, &correction(0, at, 0.0, None));
            if target {
                assert!(r.is_err());
                assert_eq!(snapshot(&s, &d), before);
            } else {
                r.unwrap();
                let w = owned_window(&s, &d, corrupt);
                assert_eq!(w.cost_status, "invalid");
            }
        }
        for target in [true, false] {
            let (s, d, at) = measured();
            let bad = if target { at } else { at - DAY };
            if target {
                s.conn()
                    .execute(
                        "UPDATE periodic_balance SET correction=0.1 WHERE meter=?1",
                        [&d.definition.id],
                    )
                    .unwrap();
            } else {
                s.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,'configured',1,0.1,0.2,0)",params![d.definition.id,i64::try_from(bad).unwrap()]).unwrap();
            }
            let before = snapshot(&s, &d);
            let r = operate(&s, &d, &correction(0, at, 0.0, None));
            if target {
                assert!(r.is_err());
                assert_eq!(snapshot(&s, &d), before);
            } else {
                r.unwrap();
                assert_eq!(owned_window(&s, &d, bad).cost_status, "invalid");
            }
        }
    }

    #[test]
    fn owned_periodic_p3_checks_each_aggregate_not_only_a_cancelled_net() {
        let (s, d, at) = measured();
        s.conn()
            .execute(
                "UPDATE periodic_balance SET consumed=?2,cost=0 WHERE meter=?1",
                params![d.definition.id, 1e308],
            )
            .unwrap();
        s.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,'',?3,0,NULL,0)",params![d.definition.id,i64::try_from(at).unwrap(),1e308]).unwrap();
        let before = snapshot(&s, &d);
        assert!(operate(&s, &d, &correction(0, at, -1e308, Some(0.0))).is_err());
        assert_eq!(snapshot(&s, &d), before);
        assert_eq!(owned_window(&s, &d, at).cost_status, "invalid");
    }

    #[test]
    fn owned_periodic_sql_and_real_commit_failure_do_not_acknowledge_a_control() {
        for deferred in [false, true] {
            let (s, d, at) = measured();
            if deferred {
                s.conn().execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE parent_key(id INTEGER PRIMARY KEY); CREATE TABLE receipt_fk(id INTEGER REFERENCES parent_key(id) DEFERRABLE INITIALLY DEFERRED); CREATE TRIGGER fail_control AFTER UPDATE ON periodic_source BEGIN INSERT INTO receipt_fk VALUES(1); END;").unwrap();
            } else {
                s.conn().execute_batch("CREATE TRIGGER fail_control BEFORE UPDATE ON periodic_source BEGIN SELECT RAISE(ABORT,'synthetic write failure'); END;").unwrap();
            }
            let before = snapshot(&s, &d);
            let r = correction(0, at, 0.1, Some(0.02));
            assert!(operate(&s, &d, &r).is_err());
            assert_eq!(snapshot(&s, &d), before);
            s.conn()
                .execute_batch("DROP TRIGGER fail_control;")
                .unwrap();
            operate(&s, &d, &r).unwrap();
            assert!(operate(&s, &d, &r).unwrap().duplicate);
        }
    }

    #[test]
    fn owned_periodic_migration_is_idempotent_and_wrong_schema_refuses() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE periodic_balance(meter TEXT,cycle INTEGER,tariff TEXT,consumed REAL,correction REAL,cost REAL,estimated INTEGER) STRICT;").unwrap();
        crate::store::sqlite::periodic_quality_schema(&mut conn).unwrap();
        crate::store::sqlite::periodic_quality_schema(&mut conn).unwrap();
        conn.execute_batch("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,estimated) VALUES('x',1,'',1,0,0)").unwrap();
        assert_eq!(
            conn.query_row("SELECT quality FROM periodic_balance", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let mut bad = Connection::open_in_memory().unwrap();
        bad.execute_batch("CREATE TABLE periodic_balance(quality REAL)")
            .unwrap();
        assert!(crate::store::sqlite::periodic_quality_schema(&mut bad).is_err());
    }

    #[test]
    fn owned_periodic_delta_calendar_assigns_instants_across_dst_and_month() {
        let cases = [
            (Cycle::Day, "2026-10-24T22:00:01Z", "2026-10-25T23:00:00Z"),
            (Cycle::Month, "2026-03-31T21:59:59Z", "2026-03-31T22:00:00Z"),
        ];
        for (kind, a, b) in cases {
            let timestamp = |s: &str| {
                u64::try_from(s.parse::<jiff::Timestamp>().unwrap().as_millisecond()).unwrap()
            };
            let (a, b) = (timestamp(a), timestamp(b));
            let store = Store::memory();
            let mut d = declaration(true);
            d.definition.cycle = kind;
            d.definition.timezone = "Europe/Paris".into();
            store
                .source_activate_pricing(&d, None, "EUR", a - 1)
                .unwrap();
            store
                .source_operation(&d, &delta(1, a, Some(0.2)), None, price(None), a)
                .unwrap();
            store
                .source_operation(&d, &delta(2, b, Some(0.3)), None, price(None), b)
                .unwrap();
            let view = store.source_control(&d, None, Some(cycle(&d, a))).unwrap();
            assert_eq!(view.balances.unwrap()[0].kwh, 0.2);
            assert_eq!(
                store
                    .source_control(&d, None, Some(cycle(&d, b)))
                    .unwrap()
                    .balances
                    .unwrap()[0]
                    .kwh,
                0.3
            );
            if kind == Cycle::Day {
                assert_eq!(cycle(&d, b) - cycle(&d, a), 25 * H);
            }
        }
    }

    #[test]
    fn owned_periodic_zero_price_and_only_new_money_overflow_keep_energy() {
        let (s, d) = setup(true, Some(0.0));
        let boundary = cycle(&d, T) + DAY;
        s.source_operation(
            &d,
            &delta(1, boundary - 1, Some(0.1)),
            None,
            price(Some(0.0)),
            boundary,
        )
        .unwrap();
        s.source_operation(
            &d,
            &delta(2, boundary, Some(0.2)),
            None,
            price(Some(0.0)),
            boundary,
        )
        .unwrap();
        let free = owned_window(&s, &d, boundary);
        assert_eq!(free.cost, Some(0.0));
        assert_eq!(free.cost_status, "known");
        let (s, d) = setup(true, Some(1e308));
        for (sequence, kwh) in [(1, 0.0), (2, 1.0), (3, 1.0)] {
            s.source_operation(
                &d,
                &delta(sequence, T + sequence, Some(kwh)),
                None,
                price(Some(1e308)),
                T + 10,
            )
            .unwrap();
        }
        let window = owned_window(&s, &d, cycle(&d, T));
        assert_eq!(window.kwh, Some(2.0));
        assert_eq!(window.cost_status, "unknown");
        let conn = s.conn();
        let rows = compartments(&conn, &d.definition, cycle(&d, T))
            .unwrap()
            .unwrap();
        assert_eq!(
            rows.iter().find(|r| r.tariff.is_some()).unwrap().cost,
            Some(1e308)
        );
        assert!(
            load(&conn, &d.definition.id)
                .unwrap()
                .unwrap()
                .pricing
                .unwrap()
                .overflow
        );
        drop(conn);
        let (s, d) = setup(true, Some(0.0));
        s.source_operation(
            &d,
            &delta(1, T + 1, Some(1e308)),
            None,
            price(Some(0.0)),
            T + 10,
        )
        .unwrap();
        let before = snapshot(&s, &d);
        assert!(
            s.source_operation(
                &d,
                &delta(2, T + 2, Some(1e308)),
                None,
                price(Some(0.0)),
                T + 10
            )
            .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
    }

    #[test]
    fn owned_periodic_quality_limit_is_observed_cycles_not_all_history() {
        let (s, d) = setup(true, None);
        operate(&s, &d, &delta(1, T + 1, None)).unwrap();
        let at = cycle(&d, T);
        for i in 0..513u64 {
            s.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,'',0.1,0,NULL,0)",params![d.definition.id,i64::try_from(at+i*DAY).unwrap()]).unwrap();
        }
        let before = snapshot(&s, &d);
        let end = at + 514 * DAY;
        assert!(
            s.source_operation(&d, &delta(2, end, Some(0.2)), None, price(None), end)
                .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
        let (s, d) = setup(true, None);
        s.source_operation(&d, &delta(1, T + 1, Some(0.2)), None, price(None), T + 10)
            .unwrap();
        for i in 1..=4100u64 {
            s.conn().execute("INSERT INTO periodic_balance(meter,cycle,tariff,consumed,correction,cost,estimated) VALUES(?1,?2,'',0.1,0,NULL,0)",params![d.definition.id,i64::try_from(at-i*DAY).unwrap()]).unwrap();
        }
        s.source_operation(&d, &delta(2, T + 2, Some(0.3)), None, price(None), T + 10)
            .unwrap();
        assert_eq!(
            s.source_control(&d, None, Some(at))
                .unwrap()
                .balances
                .unwrap()[0]
                .kwh,
            0.5
        );
    }

    #[test]
    fn owned_periodic_checkpoint_barrier_null_future_and_public_owned_guard() {
        let (s, d, at) = measured();
        let legacy = load(&s.conn(), &d.definition.id).unwrap().unwrap();
        assert!(legacy.operations.is_none());
        operate(&s, &d, &correction(0, at, 0.0, Some(0.0))).unwrap();
        let extended = load(&s.conn(), &d.definition.id).unwrap().unwrap();
        // The strict C8 outer shape is exercised, not an old executable.
        let old: LegacyCheckpoint =
            serde_json::from_value(serde_json::to_value(&legacy).unwrap()).unwrap();
        assert_eq!(old.declaration, d);
        assert_eq!(old.activated_at, T);
        assert!(old.descriptor.is_some());
        assert!(old.tracker.is_some());
        assert!(old.last_seen.is_some());
        assert!(old.first_anchor.is_some());
        assert!(!old.halted);
        assert!(old.pricing.is_some());
        assert!(
            serde_json::from_value::<LegacyCheckpoint>(serde_json::to_value(&extended).unwrap())
                .is_err()
        );
        let before = snapshot(&s, &d);
        assert!(
            s.periodic_apply(
                &d.definition,
                &Input {
                    sequence: 100,
                    ts: T + DAY,
                    change: Change::Reset { kwh: 0.0 }
                }
            )
            .is_err()
        );
        assert_eq!(snapshot(&s, &d), before);
        let mut bad = serde_json::to_value(&extended).unwrap();
        bad["operations"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<Checkpoint>(bad).is_err());
        let mut future = extended;
        future.operations.as_mut().unwrap().version = 2;
        s.conn()
            .execute(
                "UPDATE periodic_source SET checkpoint=?2 WHERE meter=?1",
                params![d.definition.id, serde_json::to_string(&future).unwrap()],
            )
            .unwrap();
        assert!(load(&s.conn(), &d.definition.id).is_err());
    }

    #[test]
    fn owned_periodic_two_concurrent_controls_apply_one_revision() {
        let (s, d, at) = measured();
        let s = std::sync::Arc::new(s);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let mut jobs = Vec::new();
        for id in ["one", "two"] {
            let store = std::sync::Arc::clone(&s);
            let d = d.clone();
            let barrier = std::sync::Arc::clone(&barrier);
            let mut r = correction(0, at, 0.1, Some(0.02));
            if let OperationRequest::Correction { request_id, .. } = &mut r {
                *request_id = id.into();
            }
            jobs.push(std::thread::spawn(move || {
                barrier.wait();
                operate(&store, &d, &r)
            }));
        }
        barrier.wait();
        let results: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            s.source_control(&d, None, None).unwrap().control_revision,
            1
        );
        assert!((owned_window(&s, &d, at).kwh.unwrap() - 0.6).abs() < 1e-9);
    }

    #[test]
    fn owned_periodic_active_binding_and_recovery_enrollment_never_adopt_history() {
        let (s, d) = setup(true, None);
        operate(&s, &d, &delta(1, T + 1, Some(0.3))).unwrap();
        let mut other = d.clone();
        other.producer = Some("other_source".into());
        let before = snapshot(&s, &d);
        assert!(operate(&s, &other, &delta(2, T + 2, Some(0.2))).is_err());
        assert_eq!(snapshot(&s, &d), before);
        let store = Store::memory();
        let d = declaration(true);
        let before = store
            .conn()
            .query_row("SELECT count(*) FROM periodic_source", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(before, 0);
        let view = store.source_control(&d, None, None);
        assert!(view.is_err());
        assert_eq!(
            store
                .conn()
                .query_row("SELECT count(*) FROM periodic_source", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let early = delta(1, T + 1, Some(0.3));
        assert!(
            store
                .source_operation(&d, &early, None, price(None), T + 2)
                .is_err()
        );
        let view = store.source_control(&d, None, None).unwrap();
        assert_eq!(view.activated_at, T + 2);
        assert!(view.state.is_none());
        assert_eq!(view.next_delivery_sequence, Some(1));
        store
            .source_operation(&d, &delta(1, T + 3, Some(0.3)), None, price(None), T + 3)
            .unwrap();
        let before = snapshot(&store, &d);
        let mut wrong = declaration(false);
        wrong.definition.id = d.definition.id.clone();
        assert!(
            store
                .source_activate_pricing(&wrong, None, "EUR", T + 4)
                .is_ok()
        );
        // Activation can suspend a changed declaration, never reinterpret it.
        assert_eq!(snapshot(&store, &d).1, before.1);
        assert_eq!(snapshot(&store, &d).2, before.2);
    }
}
