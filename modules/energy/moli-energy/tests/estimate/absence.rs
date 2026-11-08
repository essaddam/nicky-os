//! These tests deliberately use only the old bulb(view).is_none() seam, so
//! they can reproduce the old behavior separately from new profile tests.
use super::*;
use crate::powercalc_test_support as support;

fn fixture() -> DeviceView {
    support::view("LCA006", "Philips", moli_core::now_ms())
}

#[test]
fn powercalc_absence_offline_cache_is_unknown_not_zero() {
    let mut view = fixture();
    view.online = Some(false);
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_missing_on_is_unknown_not_standby() {
    let mut view = fixture();
    view.state.remove("on");
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_null_on_is_unknown_not_standby() {
    let mut view = fixture();
    support::put(&mut view, "on", Value::Null, moli_core::now_ms());
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_invalid_on_is_unknown_not_standby() {
    let mut view = fixture();
    support::put(
        &mut view,
        "on",
        Value::Text("missing".into()),
        moli_core::now_ms(),
    );
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_missing_brightness_is_not_full_power() {
    let mut view = fixture();
    view.state.remove("brightness");
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_null_brightness_is_not_full_power() {
    let mut view = fixture();
    support::put(&mut view, "brightness", Value::Null, moli_core::now_ms());
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_nonfinite_brightness_is_unknown() {
    for value in [f64::NAN, f64::INFINITY] {
        let mut view = fixture();
        support::put(
            &mut view,
            "brightness",
            Value::Float(value),
            moli_core::now_ms(),
        );
        assert!(bulb(&view).is_none());
    }
}

#[test]
fn powercalc_absence_brightness_outside_domain_is_not_clamped() {
    for value in [-1.0, 0.0, 101.0] {
        let mut view = fixture();
        support::put(
            &mut view,
            "brightness",
            Value::Float(value),
            moli_core::now_ms(),
        );
        assert!(bulb(&view).is_none());
    }
}

#[test]
fn powercalc_absence_lost_white_input_is_not_color_mode_evidence() {
    let mut view = fixture();
    view.state.remove("temperature");
    view.state.remove("color_mode");
    assert!(bulb(&view).is_none());
}

#[test]
fn powercalc_absence_stale_and_future_inputs_are_unknown() {
    let now = moli_core::now_ms();
    for ts in [now - crate::meter::MAX_HOLD_MS, now + 86_400_000] {
        let mut view = fixture();
        support::put(&mut view, "on", Value::Bool(true), ts);
        assert!(bulb(&view).is_none());
    }
}
