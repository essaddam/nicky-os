use super::*;
use crate::powercalc_test_support as support;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

const NOW: u64 = 2_000_000;

#[test]
fn powercalc_three_exact_profiles_and_published_aliases_are_known() {
    for (model, standby) in [
        ("LED1732G11", 0.26),
        ("LED1649C5", 0.4),
        ("LED1624G9", 0.48),
    ] {
        let profile = profile_of("IKEA", model).unwrap();
        close(profile.standby, standby);
        for alias in profile.models {
            assert!(std::ptr::eq(
                profile_of("IKEA of Sweden", alias).unwrap(),
                profile
            ));
        }
        assert!(profile_of("Unrelated manufacturer", model).is_none());
    }
    assert!(profile_of("Philips", "9290012573A").is_none());
    assert!(profile_of("Philips", "9290022166").is_none());
    assert!(profile_of("IKEA", "LED1537R6/LED1739R5").is_none());
    assert!(profile_of("IKEA", "LED1732G12").is_none());
}

#[test]
fn powercalc_duplicate_alias_never_selects_the_first_profile() {
    let profile = &ADDED_PROFILES[0];
    assert!(unique_profile([profile, profile].into_iter(), "IKEA", profile.models[0]).is_none());
}

#[test]
fn powercalc_logical_off_available_has_attested_standby() {
    let mut view = support::view("LED1732G11", "IKEA", NOW);
    support::put(&mut view, "on", Value::Bool(false), NOW - 1);
    view.state.remove("brightness");
    view.state.remove("temperature");
    view.state.remove("color_mode");
    let power = bulb_at(&view, NOW).unwrap();
    close(power.watts, 0.26);
    assert_eq!(power.ts, NOW - 1);
    assert_eq!(power.valid_until, NOW - 1 + MAX_HOLD_MS);
    view.online = None;
    assert!(bulb_at(&view, NOW).is_none());
}

#[test]
fn powercalc_brightness_white_and_color_use_their_condensed_curves() {
    for (model, expected) in [
        ("LED1732G11", 10.35),
        ("LED1649C5", 5.55),
        ("LED1624G9", 4.84),
    ] {
        let mut view = support::view(model, "IKEA", NOW);
        support::put(&mut view, "brightness", Value::Float(100.0), NOW);
        close(bulb_at(&view, NOW).unwrap().watts, expected);
    }
    let mut color = support::view("LED1624G9", "IKEA", NOW);
    support::put(&mut color, "brightness", Value::Float(100.0), NOW);
    support::put(&mut color, "color_mode", Value::Text("rgb".into()), NOW);
    color.state.remove("temperature");
    close(bulb_at(&color, NOW).unwrap().watts, 3.09);
    color.state.remove("color");
    assert!(bulb_at(&color, NOW).is_none());
}

#[test]
fn powercalc_mode_and_required_dimensions_cannot_be_guessed() {
    let mut view = support::view("LED1624G9", "IKEA", NOW);
    view.state.remove("color_mode");
    assert!(bulb_at(&view, NOW).is_none());
    support::put(
        &mut view,
        "color_mode",
        Value::Text("color_temp".into()),
        NOW,
    );
    support::put(&mut view, "temperature", Value::Null, NOW);
    assert!(bulb_at(&view, NOW).is_none());
    let mut white = support::view("LED1649C5", "IKEA", NOW);
    support::put(&mut white, "color_mode", Value::Text("rgb".into()), NOW);
    assert!(bulb_at(&white, NOW).is_none());
}

#[test]
fn powercalc_raw_brightness_scale_and_interpolation_keep_units() {
    let mut view = support::view("LED1649C5", "IKEA", NOW);
    let device = std::sync::Arc::make_mut(&mut view.device);
    let point = device
        .points
        .iter_mut()
        .find(|p| p.semantic == Semantic::Brightness)
        .unwrap();
    point.unit = None;
    point.kind = Kind::Numeric {
        min: Some(0.0),
        max: Some(255.0),
        step: None,
    };
    support::put(&mut view, "brightness", Value::Float(136.0), NOW);
    let power = bulb_at(&view, NOW).unwrap();
    close(power.watts, f64::midpoint(1.63, 1.91));
    support::put(&mut view, "brightness", Value::Float(1.0), NOW);
    close(bulb_at(&view, NOW).unwrap().watts, 0.73);
}

#[test]
fn powercalc_recalculation_keeps_oldest_source_timestamp_and_expiration() {
    let view = support::view("LED1732G11", "IKEA", NOW);
    let first = bulb_at(&view, NOW).unwrap();
    let later = bulb_at(&view, NOW + 1).unwrap();
    assert_eq!(first, later);
    assert!(bulb_at(&view, NOW + MAX_HOLD_MS).is_none());
    assert!(bulb_at(&view, NOW - 1).is_none());
}

#[test]
fn powercalc_incomplete_or_duplicate_fixture_is_not_a_total() {
    let mut parent = support::view("Luminaire", "Moli", NOW);
    std::sync::Arc::make_mut(&mut parent.device).members =
        vec![DeviceId::from("synthetic:a"), DeviceId::from("synthetic:b")];
    let a = support::view("LED1649C5", "IKEA", NOW);
    assert!(
        complete(&parent, NOW, |id| (id.as_str() == "synthetic:a")
            .then(|| a.clone()))
        .is_none()
    );
    let total = complete(&parent, NOW, |_| Some(a.clone())).unwrap();
    close(total.watts, 2.0 * bulb_at(&a, NOW).unwrap().watts);
    std::sync::Arc::make_mut(&mut parent.device).members[1] = DeviceId::from("synthetic:a");
    assert!(complete(&parent, NOW, |_| Some(a.clone())).is_none());
}

#[test]
fn powercalc_pending_integral_stops_on_loss_expiry_and_resume_without_backfill() {
    let power = Power {
        watts: 1000.0,
        ts: NOW,
        valid_until: NOW + MAX_HOLD_MS,
    };
    let mut held = Accumulator::new(Reading { kwh: 0.0, ts: NOW });
    assert!(held.start(power, NOW));
    let end = held.finish(NOW + 60_000, NOW);
    close(end.kwh, 1.0 / 60.0);
    for tick in 1..=5 {
        assert_eq!(held.finish(NOW + 60_000 + tick * 300_000, NOW), end);
    }
    let resumed = Power {
        watts: 1000.0,
        ts: NOW + 2_000_000,
        valid_until: NOW + 2_000_000 + MAX_HOLD_MS,
    };
    assert!(held.start(resumed, NOW + 2_000_000));
    let result = held.finish(NOW + 2_060_000, NOW);
    close(result.kwh, 2.0 / 60.0);
    // A pending write can be retried without advancing its known interval.
    assert_eq!(held.finish(NOW + 2_360_000, NOW), result);
    let mut expiry = Accumulator::new(Reading { kwh: 0.0, ts: NOW });
    assert!(expiry.start(power, NOW));
    let result = expiry.finish(NOW + 2 * MAX_HOLD_MS, NOW);
    assert_eq!(result.ts, NOW + MAX_HOLD_MS);
    close(result.kwh, 0.25);
}

#[test]
fn powercalc_bounded_fixture_capacity_and_work_budget() {
    let mut parent = support::view("Luminaire", "Moli", NOW);
    let mut members = std::collections::HashMap::new();
    for i in 0..MAX_AGGREGATE_SOURCES {
        let id = DeviceId::from(format!("synthetic:leaf_{i}"));
        let mut view = support::view("LED1649C5", "IKEA", NOW);
        std::sync::Arc::make_mut(&mut view.device).id = id.clone();
        std::sync::Arc::make_mut(&mut parent.device)
            .members
            .push(id.clone());
        members.insert(id, view);
    }
    let started = std::time::Instant::now();
    for _ in 0..128 {
        let result = complete(&parent, NOW, |id| members.get(id).cloned()).unwrap();
        close(result.watts, 52.01);
        assert_eq!(result.ts, NOW);
        assert_eq!(result.valid_until, NOW + MAX_HOLD_MS);
    }
    eprintln!(
        "powercalc:128x32 bounded member estimates in {:?} (native debug; no production latency or memory claim)",
        started.elapsed()
    );
    std::sync::Arc::make_mut(&mut parent.device)
        .members
        .push(DeviceId::from("synthetic:overflow"));
    let mut reads = 0;
    assert!(
        complete(&parent, NOW, |id| {
            reads += 1;
            members.get(id).cloned()
        })
        .is_none()
    );
    assert_eq!(
        reads, 0,
        "reject the oversized fixture before traversing it"
    );
}
