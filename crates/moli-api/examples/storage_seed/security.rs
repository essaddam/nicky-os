//! Extend only the busiest event series with the original synthetic hourly pattern.
use super::{Floors, H, Path, Shape, Store, Value, ensure, fixture, json};
use anyhow::Context as _;

pub(super) fn extend(store: &Store, root: &Path, shape: &Shape) -> anyhow::Result<()> {
    let path = root.join("fixture-meta.json");
    let mut metadata: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    ensure!(
        metadata.get("events_span_hours").is_none(),
        "already extended"
    );
    let series = shape
        .series
        .iter()
        .filter(|s| s.event)
        .max_by_key(|s| s.hours.iter().sum::<u64>())
        .context("no event series")?;
    let point = fixture::point(series.id);
    ensure!(metadata["events"] == point, "event fixture mismatch");
    ensure!(!series.hours.is_empty(), "empty event pattern");
    let end = metadata["to"]
        .as_u64()
        .context("missing fixture end")?
        .div_ceil(H)
        * H;
    // Keep one extra day so the moving HTTP window contains thirty complete days.
    let from = end.checked_sub(744 * H).context("fixture before epoch")?;
    let existing_from = metadata["from"].as_u64().context("missing fixture start")?;
    ensure!(from < existing_from, "fixture already covers thirty days");
    ensure!(
        store.series(&point, from, existing_from - 1, 1)?.total == 0,
        "event extension would overlap existing data"
    );
    let mut added = 0_u64;
    for (hour, start) in (from..existing_from)
        .step_by(usize::try_from(H)?)
        .enumerate()
    {
        let count = series.hours[hour % series.hours.len()];
        let rows = (0..count)
            .map(|offset| {
                (
                    point.clone().into(),
                    Value::Bool(offset % 2 == 1),
                    start + offset * H / count.max(1),
                )
            })
            .filter(|row| row.2 < existing_from)
            .collect::<Vec<_>>();
        for chunk in rows.chunks(500) {
            store.record(
                chunk,
                false,
                Some(&|_| Floors {
                    first: 31,
                    certain: 31,
                }),
            )?;
            added += u64::try_from(chunk.len())?;
        }
    }
    ensure!(
        added > 0 && store.series(&point, from, existing_from - 1, 1)?.total == added,
        "incomplete thirty-day event fixture"
    );
    metadata["samples"] = json!(metadata["samples"].as_u64().context("missing samples")? + added);
    metadata["events_span_hours"] = json!(744);
    metadata["events_from"] = json!(from);
    metadata["events_added"] = json!(added);
    std::fs::write(path, serde_json::to_vec_pretty(&metadata)?)?;
    println!(
        "{}",
        json!({"events_span_hours":744,"events_added":added,"events_from":from})
    );
    Ok(())
}
