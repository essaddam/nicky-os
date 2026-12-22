//! Faults affect only the synthetic child processes owned by this assembly.
#[cfg(target_os = "linux")]
use crate::support;
#[cfg(target_os = "linux")]
use moli_modules::plan::Mode;

#[cfg(target_os = "linux")]
#[tokio::test]
async fn host_death_recovers_with_a_new_generation_in_each_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut running = support::Assembly::start(mode).await;
        let before = running.get("/api/modules-fixture").await;
        let role = if mode == Mode::Merged { "core" } else { "host" };
        let pid = running
            .children
            .iter()
            .find(|child| child["role"] == role)
            .unwrap()["pid"]
            .as_u64()
            .unwrap();
        running.signal_owned_role(pid, role);
        if mode != Mode::Merged {
            running.wait_unavailable().await;
        }
        running.restarted(role, pid).await;
        running.healthy_again().await;
        let after = running.get("/api/modules-fixture").await;
        let mut changed = 0;
        for old in before["ownership"].as_array().unwrap() {
            let new = after["ownership"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["module"] == old["module"])
                .unwrap();
            if new["generation"] != old["generation"] {
                changed += 1;
            }
            assert_eq!(new["available"], true);
        }
        assert_eq!(
            changed,
            match mode {
                Mode::Isolated => 1,
                Mode::Grouped => 2,
                Mode::Merged => 3,
            }
        );
        running.stop();
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn broker_death_rebuilds_the_plan_in_each_topology() {
    for mode in [Mode::Merged, Mode::Grouped, Mode::Isolated] {
        let mut running = support::Assembly::start(mode).await;
        let before = running.get("/api/modules-fixture").await;
        // In merged mode the router lives inside the core process.
        let role = if mode == Mode::Merged {
            "core"
        } else {
            "broker"
        };
        let pid = running
            .children
            .iter()
            .find(|child| child["role"] == role)
            .unwrap()["pid"]
            .as_u64()
            .unwrap();
        running.signal_owned_role(pid, role);
        running.restarted(role, pid).await;
        let old_core = running
            .children
            .iter()
            .find(|child| child["role"] == "core")
            .unwrap()["pid"]
            .as_u64()
            .unwrap();
        if role == "broker" {
            running.restarted("core", old_core).await;
        }
        running.healthy_again().await;
        let after = running.get("/api/modules-fixture").await;
        for old in before["ownership"].as_array().unwrap() {
            let new = after["ownership"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["module"] == old["module"])
                .unwrap();
            assert_ne!(new["generation"], old["generation"]);
            assert_eq!(new["available"], true);
        }
        running.stop();
    }
}
