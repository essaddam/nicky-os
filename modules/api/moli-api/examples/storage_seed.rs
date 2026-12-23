//! Native C2 fixture generator. Input contains only the private anonymized workload shape.
//! All persisted names, devices, states and energy values below are synthetic.
#[path = "storage_seed/fixture.rs"]
mod fixture;
#[path = "storage_seed/security.rs"]
mod security;
use anyhow::{Context as _, ensure};
use moli_core::Value;
use moli_history::{Floors, Store};
use moli_storage::{HotStore, Limits};
use serde::Deserialize;
use serde_json::json;
use std::time::Instant;
use std::{collections::HashMap, path::Path};
const H: u64 = 3_600_000;
#[derive(Deserialize)]
struct Series {
    id: u64,
    hours: Vec<u64>,
    power: bool,
    event: bool,
}
#[derive(Deserialize)]
struct Shape {
    replicas: u64,
    base_series: u64,
    series: Vec<Series>,
    choices: HashMap<String, u64>,
    raw_fixture_epoch_ms: u64,
    raw_fixture_end_ms: u64,
    energy_meters: u64,
    energy_now_ms: u64,
    periods: HashMap<String, Vec<u64>>,
    chart_months: Vec<u64>,
}
fn shifted(value: u64, delta: i128) -> anyhow::Result<u64> {
    Ok(u64::try_from(i128::from(value) + delta)?)
}
fn main() -> anyhow::Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    ensure!(
        args.len() == 5 || (args.len() == 6 && args[5] == "--extend-events-30d"),
        "usage: storage_seed SHAPE DIRECTORY sqlite|turso ANCHOR_MS [--extend-events-30d]"
    );
    let shape: Shape = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let root = Path::new(&args[2]);
    let extend = args.len() == 6;
    ensure!(extend || !root.exists(), "fixture directory must be new");
    ensure!(!extend || root.is_dir(), "fixture directory must exist");
    std::fs::create_dir_all(root)?;
    let hot = match args[3].as_str() {
        "sqlite" => None,
        "turso" => Some(HotStore::open(
            &root.join("moli.db"),
            "Europe/Paris",
            Limits::default(),
        )?),
        _ => anyhow::bail!("unknown backend"),
    };
    let store = match &hot {
        None => Store::open(&root.join("history.db"))?,
        Some(hot) => Store::open_hot(hot.clone())?,
    };
    if extend {
        return security::extend(&store, root, &shape);
    }
    let anchor = args[4].parse::<u64>()? / H * H;
    let delta = i128::from(anchor / H) * i128::from(H)
        - i128::from(shape.raw_fixture_end_ms.div_ceil(H)) * i128::from(H);
    let (count, history_ms, mut transactions) = load_history(&store, &shape, delta)?;
    let energy_delta = i128::from(anchor) - i128::from(shape.energy_now_ms);
    let config = fixture::energy_config(shape.energy_meters)?;
    let energy_started = Instant::now();
    let mut energy = Vec::new();
    let from = shape
        .periods
        .get("previous_month")
        .and_then(|period| period.first())
        .context("missing energy window")?;
    for original in (*from..shape.energy_now_ms).step_by(usize::try_from(H)?) {
        for meter in 0..shape.energy_meters {
            energy.push(moli_energy::ImportRow {
                meter: format!("meter{meter}"),
                hour: shifted(original, energy_delta)?,
                kwh: 0.02,
            });
        }
    }
    let recent_energy_hours = energy.len();
    for original in shape
        .chart_months
        .iter()
        .copied()
        .filter(|hour| hour < from)
    {
        for meter in 0..shape.energy_meters {
            energy.push(moli_energy::ImportRow {
                meter: format!("meter{meter}"),
                hour: shifted(original, energy_delta)?,
                kwh: 0.02,
            });
        }
    }
    let report = match hot {
        Some(hot) => moli_energy::import_hot(hot, &config, &energy)?,
        None => moli_energy::import(&root.join("energy.db"), &config, &energy)?,
    };
    ensure!(
        report.invalid == 0 && report.inserted == energy.len(),
        "incomplete fixture import"
    );
    let metadata = json!({"backend":args[3],"points":shape.base_series*shape.replicas,"samples":count,"energy_meters":shape.energy_meters,"energy_from":shifted(*from,energy_delta)?,"energy_to":shifted(shape.energy_now_ms,energy_delta)?,"energy_hours":report.inserted,"recent_energy_hours":recent_energy_hours,"older_month_anchors":report.inserted-recent_energy_hours,"sparklines":sparklines(&shape),"events":events(&shape),"history_ms":history_ms,"energy_ms":energy_started.elapsed().as_secs_f64()*1000.0,"batch_ms":quantiles(&mut transactions),"busy":fixture::point(shape.choices["busiest_any"]),"power":fixture::point(shape.choices["busy_power"]),"median":fixture::point(shape.choices["median_power"]),"stable":fixture::point(shape.choices["stable_power"]),"from":shifted(shape.raw_fixture_epoch_ms,delta)?,"to":shifted(shape.raw_fixture_end_ms,delta)?});
    std::fs::write(
        root.join("fixture-meta.json"),
        serde_json::to_vec_pretty(&metadata)?,
    )?;
    fixture::devices(root, &shape)?;
    println!("{metadata}");
    Ok(())
}
fn load_history(
    store: &Store,
    shape: &Shape,
    delta: i128,
) -> anyhow::Result<(usize, f64, Vec<f64>)> {
    let started = Instant::now();
    let mut count = 0;
    let mut transactions = Vec::new();
    let hours = shape.series.first().context("empty shape")?.hours.len();
    for hour in 0..hours {
        let mut rows = Vec::new();
        for replica in 0..shape.replicas {
            for series in &shape.series {
                let point = series.id + replica * shape.base_series;
                let n = series.hours[hour];
                for offset in 0..n {
                    let ts = shifted(
                        shape.raw_fixture_epoch_ms
                            + u64::try_from(hour)? * H
                            + offset * H / n.max(1),
                        delta,
                    )?;
                    let value = if series.event {
                        Value::Bool(offset % 2 == 1)
                    } else {
                        numeric(point, offset)
                    };
                    rows.push((fixture::point(point).into(), value, ts));
                }
            }
        }
        rows.sort_by_key(|row| row.2);
        for chunk in rows.chunks(500) {
            let before = Instant::now();
            store.record(
                chunk,
                false,
                Some(&|_| Floors {
                    first: 30,
                    certain: 30,
                }),
            )?;
            transactions.push(before.elapsed().as_secs_f64() * 1000.0);
            count += chunk.len();
        }
    }
    let history_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok((count, history_ms, transactions))
}

#[allow(clippy::cast_precision_loss)]
fn numeric(point: u64, offset: u64) -> Value {
    Value::Float(10.0 + (point % 100) as f64 + (offset % 20) as f64 / 10.0)
}
fn quantiles(values: &mut [f64]) -> serde_json::Value {
    values.sort_by(f64::total_cmp);
    let p95 = values
        .len()
        .saturating_mul(95)
        .div_ceil(100)
        .saturating_sub(1);
    json!({"count":values.len(),"p95":values.get(p95),"max":values.last()})
}

fn sparklines(shape: &Shape) -> Vec<String> {
    let mut power = shape
        .series
        .iter()
        .filter(|series| series.power)
        .collect::<Vec<_>>();
    power.sort_by_key(|series| std::cmp::Reverse(series.hours.iter().sum::<u64>()));
    power
        .into_iter()
        .take(20)
        .map(|series| fixture::point(series.id))
        .collect()
}
fn events(shape: &Shape) -> Option<String> {
    shape
        .series
        .iter()
        .filter(|series| series.event)
        .max_by_key(|series| series.hours.iter().sum::<u64>())
        .map(|series| fixture::point(series.id))
}
