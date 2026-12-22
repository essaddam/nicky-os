//! Actual assembled processes must be provided by the allocated build.
#[path = "incidents.rs"]
mod incidents;
mod native_only;
pub mod support;
use anyhow::Context as _;
use moli_modules::plan::Mode;
#[tokio::test]
async fn v7_t10_three_topologies_keep_fixture_identity_and_canonical_values() {
    let mut reference = None;
    for (mode, expected) in [
        (Mode::Merged, 1usize),
        (Mode::Grouped, 3),
        (Mode::Isolated, 4),
    ] {
        let running = support::Assembly::start(mode).await;
        let data = running.devices().await;
        let ownership = running.get("/api/modules-fixture").await;
        let children = running.children.clone();
        let command = async {
            let mut observer = running
                .observer()
                .await
                .context("topology observer bootstrap")?;
            let device = observer.descriptions["fixture_one"]["devices"][0]["id"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("fixture device"))?
                .to_owned();
            let point = format!("{device}/on");
            let before = observer.values[&point]["value"]
                .as_bool()
                .ok_or_else(|| anyhow::anyhow!("fixture boolean"))?;
            let at = observer.seen.len();
            let result = observer
                .command("same_command", &point, serde_json::json!(!before))
                .await
                .context("topology command result")?;
            let _ = observer
                .snapshot("after_same_command")
                .await
                .context("topology snapshot after command")?;
            let echo = observer.seen[at..]
                .iter()
                .any(|row| row["point"] == point && row["value"] == !before);
            observer.close().await?;
            Ok::<_, anyhow::Error>((result, echo))
        }
        .await;
        running.stop();
        let (command, echo) = command.unwrap();
        assert_eq!(command["status"], "non_envoye");
        assert_eq!(command["reason"], "simulation");
        assert_eq!(command["sent"], false);
        assert_eq!(command["state_confirmed"], false);
        assert!(!echo);
        assert_eq!(
            children.len(),
            expected,
            "core+broker/hosts count, master counted separately"
        );
        let owners = ownership["ownership"].as_array().unwrap();
        assert_eq!(owners.len(), 3);
        for owner in owners.iter().filter(|owner| owner["module"] != "personnes") {
            let generation = owner["generation"].as_str().unwrap();
            assert_eq!(generation.len(), 32);
            assert!(generation.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(owner["sequence"].as_u64().unwrap() > 0);
            assert!(owner["rank"].as_u64().unwrap() >= owner["sequence"].as_u64().unwrap());
        }
        let canonical = support::canonical(&data);
        assert_eq!(canonical.len(), 2);
        if let Some(previous) = &reference {
            assert_eq!(&canonical, previous);
        } else {
            reference = Some(canonical);
        }
    }
}
#[cfg(target_os = "linux")]
#[tokio::test]
async fn v7_t11_isolated_host_death_preserves_master_core_and_other_host() {
    let mut running = support::Assembly::start(Mode::Isolated).await;
    let before = running.devices().await;
    let host = running
        .children
        .iter()
        .find(|child| child["role"] == "host")
        .unwrap()["pid"]
        .as_u64()
        .unwrap();
    running.signal_owned(host);
    let after = running.wait_unavailable().await;
    let alive = running.child.try_wait().unwrap().is_none();
    running.stop();
    assert!(alive);
    assert_eq!(
        before.as_array().unwrap().len(),
        after.as_array().unwrap().len()
    );
    assert!(
        after
            .as_array()
            .unwrap()
            .iter()
            .any(|device| device["online"] == true)
    );
    assert!(
        after
            .as_array()
            .unwrap()
            .iter()
            .any(|device| device["online"] == false)
    );
}

#[tokio::test]
async fn v7_public_second_module_runs_unchanged_in_every_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let running = support::Assembly::synthetic(mode).await;
        let result = async {
            let mut observer = running.observer().await?;
            let description = &observer.descriptions["fixture_two"];
            let points = description["devices"][0]["points"]
                .as_array()
                .context("synthetic points")?;
            assert!(points.iter().any(|p| p["key"] == "color.x"));
            assert!(points.iter().any(|p| p["kind"]["type"] == "button"));
            let point = "fixture_two:device/on";
            assert_eq!(observer.values[point]["value"], false);
            let outcome = observer
                .command("synthetic_public_order", point, serde_json::json!(true))
                .await?;
            assert_eq!(outcome["status"], "confirme");
            assert_eq!(outcome["sent"], true);
            assert_eq!(outcome["state_confirmed"], true);
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                for sequence in 0..30 {
                    observer
                        .snapshot(&format!("synthetic_state_{sequence}"))
                        .await?;
                    if observer.values[point]["value"] == true {
                        return Ok::<_, anyhow::Error>(());
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                anyhow::bail!("synthetic observation absent")
            })
            .await??;
            assert!(!observer.values.contains_key("fixture_two:device/press"));
            observer.close().await
        }
        .await;
        running.stop();
        result.unwrap();
    }
}

async fn check_native_persistence(running: &support::Assembly) -> anyhow::Result<()> {
    let listing = running.get("/api/automations").await;
    let mut automation = listing["automations"]
        .as_array()
        .context("automation listing")?
        .iter()
        .find(|row| row["automation"]["id"] == "facade_persistence")
        .context("persisted automation loaded in V7")?["automation"]
        .clone();
    assert_eq!(automation["enabled"], false);
    automation["name"] = serde_json::json!("Synthetic persisted edit");
    let (status, _, saved) = running
        .request(
            "PUT",
            "/api/automations/facade_persistence",
            &automation.to_string(),
        )
        .await?;
    assert_eq!(status, 200);
    assert_eq!(saved["automation"]["enabled"], false);
    let persisted: serde_json::Value = serde_json::from_slice(&std::fs::read(
        running.directory().join("data/automations.json"),
    )?)?;
    assert!(
        persisted["automations"]
            .as_array()
            .context("disk automations")?
            .iter()
            .any(|row| row["id"] == "facade_persistence"
                && row["name"] == "Synthetic persisted edit"
                && row["enabled"] == false)
    );
    Ok(())
}

#[tokio::test]
async fn v7_legacy_automation_persistence_works_in_every_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let running = support::Assembly::facade(mode).await;
        let result = check_native_persistence(&running).await;
        running.stop();
        result.unwrap();
    }
}

#[tokio::test]
async fn v7_legacy_facade_demo_and_hub_helpers_work_in_every_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let running = support::Assembly::facade(mode).await;
        let result = async {
            let mut source = running.observer().await?;
            assert_eq!(
                source.descriptions["hue"]["devices"]
                    .as_array()
                    .context("demo inventory")?
                    .len(),
                1
            );
            let point = "hue:suspension-1/on";
            let before = source.values[point]["value"]
                .as_bool()
                .context("demo state")?;
            let outcome = source
                .command("native_demo", point, serde_json::json!(!before))
                .await?;
            assert_eq!(outcome["status"], "non_envoye");
            assert_eq!(outcome["reason"], "simulation");
            let _ = source.snapshot("after_native").await?;
            assert_eq!(source.values[point]["value"], !before);
            let outcome = source
                .command(
                    "native_button",
                    "local_helpers:button/press",
                    serde_json::Value::Null,
                )
                .await?;
            assert_eq!(outcome["status"], "accepte");
            let _ = source.snapshot("after_native_button").await?;
            assert!(!source.values.contains_key("local_helpers:button/press"));
            assert_eq!(source.values["local_helpers:counter/value"]["value"], 0);
            assert_eq!(
                source.values["local_helpers:counter/value"]["stamp"]["quality"],
                "computed"
            );
            assert_eq!(
                source.values["local_helpers:calculation/value"]["value"],
                serde_json::Value::Null
            );
            assert_eq!(
                source.values["local_helpers:calculation/value"]["stamp"]["quality"],
                "unknown"
            );
            assert!(source.values.contains_key("local_helpers:timer/state"));
            assert!(
                source
                    .values
                    .contains_key("local_helpers:calculation/value")
            );
            source.close().await?;
            let mut lights = running.observer().await?;
            let outcome = lights
                .command(
                    "native_composite",
                    "lumieres:synthetic/on",
                    serde_json::json!(false),
                )
                .await?;
            assert_eq!(outcome["status"], "accepte");
            lights.close().await?;
            let ownership = running.get("/api/modules-fixture").await;
            assert!(
                ownership["ownership"]
                    .as_array()
                    .context("owners")?
                    .iter()
                    .all(|o| o["available"] == true)
            );
            anyhow::Ok(())
        }
        .await;
        running.stop();
        result.unwrap();
    }
}

#[tokio::test]
#[ignore = "Campagne explicite #148 : démarrage maison complète non qualifié ; scripts/check-v7-startup.sh"]
async fn v7_full_demo_configuration_publishes_every_native_state_in_three_topologies() {
    let expected = support::villa_expected();
    assert!(expected.len() >= 20);
    assert!(expected.values().map(Vec::len).sum::<usize>() > 200);
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        eprintln!("DEMO_MODE {mode:?}");
        let running = support::Assembly::villa(mode).await;
        let result = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            loop {
                let status = running.get("/api/modules-fixture").await;
                let owners = status["ownership"].as_array().unwrap();
                let devices = running.get("/api/devices").await;
                if expected.iter().all(|(id, points)| {
                    owners
                        .iter()
                        .any(|owner| owner["module"] == *id && owner["available"] == true)
                        && points
                            .iter()
                            .all(|point| support::state_point(&devices, point).is_some())
                }) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
        .await;
        if result.is_err() {
            eprintln!("DEMO_EXPECTED {expected:?}");
            eprintln!("DEMO_OWNERS {}", running.get("/api/modules-fixture").await);
        }
        running.stop();
        result.unwrap();
    }
}
