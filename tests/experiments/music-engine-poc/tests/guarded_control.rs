//! Synthetic, in-process host permissions. No Hub, broker, socket or device.
use anyhow::{Result, ensure};
use moli_music_engine_poc::{
    engine::{Command, Engine, GuardedCommand, HostPermit, Render, State},
    sink::BoundedSink,
    source::Catalog,
};
use std::time::{Duration, Instant};

struct Permit {
    allowed: bool,
    calls: usize,
}

impl HostPermit for Permit {
    fn check(&mut self, request: &GuardedCommand<'_>) -> Result<()> {
        self.calls += 1;
        ensure!(!request.session.is_empty(), "missing session");
        ensure!(self.allowed, "synthetic host refused the order");
        Ok(())
    }
}

fn engine() -> Engine<BoundedSink> {
    let mut engine =
        Engine::new(Catalog::synthetic().unwrap(), BoundedSink::new(1).unwrap()).unwrap();
    let sources = engine
        .catalog()
        .list()
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    // Trusted fixture initialization, not a client command.
    engine.apply(0, Command::ReplaceQueue { sources }).unwrap();
    engine
}

fn apply(engine: &mut Engine<BoundedSink>, command: Command, permit: &mut Permit) {
    let snapshot = engine.snapshot();
    engine
        .apply_guarded(
            GuardedCommand {
                session: &snapshot.session,
                expected_revision: snapshot.queue_revision,
                deadline: Instant::now() + Duration::from_secs(60),
                command,
            },
            permit,
        )
        .unwrap();
}

#[test]
fn denied_or_revoked_host_permission_preserves_state_and_pending_pcm() {
    let mut engine = engine();
    let mut permit = Permit {
        allowed: true,
        calls: 0,
    };
    apply(&mut engine, Command::Play { index: 0 }, &mut permit);
    engine.render_next(32).unwrap();
    apply(&mut engine, Command::Pause, &mut permit);
    permit.allowed = false;
    let snapshot = engine.snapshot();
    let before = serde_json::to_value(&snapshot).unwrap();
    assert!(
        engine
            .apply_guarded(
                GuardedCommand {
                    session: &snapshot.session,
                    expected_revision: snapshot.queue_revision,
                    deadline: Instant::now() + Duration::from_secs(60),
                    command: Command::Resume,
                },
                &mut permit,
            )
            .is_err()
    );
    assert_eq!(permit.calls, 3);
    assert_eq!(serde_json::to_value(engine.snapshot()).unwrap(), before);
    assert_eq!(engine.sink().queued_bytes(), 128);
    assert_eq!(engine.render_next(1).unwrap(), Render::Idle);
}

#[test]
fn stale_session_revision_and_expired_order_never_reach_the_permit() {
    let mut engine = engine();
    let mut permit = Permit {
        allowed: true,
        calls: 0,
    };
    let snapshot = engine.snapshot();
    let before = serde_json::to_value(&snapshot).unwrap();
    let expired = Instant::now();
    let future = expired + Duration::from_secs(60);
    for (session, revision, deadline) in [
        ("old-session", snapshot.queue_revision, future),
        (snapshot.session.as_str(), 0, future),
        (snapshot.session.as_str(), snapshot.queue_revision, expired),
    ] {
        assert!(
            engine
                .apply_guarded(
                    GuardedCommand {
                        session,
                        expected_revision: revision,
                        deadline,
                        command: Command::Play { index: 0 },
                    },
                    &mut permit,
                )
                .is_err()
        );
        assert_eq!(serde_json::to_value(engine.snapshot()).unwrap(), before);
    }
    assert_eq!(permit.calls, 0);
    assert_eq!(engine.sink().queued_bytes(), 0);
}

#[test]
fn authorized_control_reuses_backpressure_and_stop_purges_pending_pcm() {
    let mut engine = engine();
    let mut permit = Permit {
        allowed: true,
        calls: 0,
    };
    apply(&mut engine, Command::Play { index: 0 }, &mut permit);
    engine.render_next(1024).unwrap();
    let before = serde_json::to_value(engine.snapshot()).unwrap();
    for _ in 0..1000 {
        assert_eq!(engine.render_next(1024).unwrap(), Render::Backpressure);
    }
    assert_eq!(serde_json::to_value(engine.snapshot()).unwrap(), before);
    assert_eq!(engine.sink().queued_bytes(), 4096);
    apply(&mut engine, Command::Stop, &mut permit);
    assert_eq!(permit.calls, 2);
    assert_eq!(engine.snapshot().state, State::Stopped);
    assert_eq!(engine.snapshot().frame, 0);
    assert_eq!(engine.sink().queued_bytes(), 0);
    assert!(engine.sink_mut().pop().is_none());
    assert_eq!(engine.render_next(1024).unwrap(), Render::Idle);
}

#[test]
fn restoration_stays_silent_and_rejects_a_previous_session_with_a_valid_permit() {
    let mut original = engine();
    let mut permit = Permit {
        allowed: true,
        calls: 0,
    };
    apply(&mut original, Command::Play { index: 0 }, &mut permit);
    let old_session = original.snapshot().session;
    let mut restored = Engine::restore(
        Catalog::synthetic().unwrap(),
        BoundedSink::new(1).unwrap(),
        original.queue(),
    )
    .unwrap();
    assert_eq!(restored.render_next(1).unwrap(), Render::Idle);
    assert!(
        restored
            .apply_guarded(
                GuardedCommand {
                    session: &old_session,
                    expected_revision: restored.queue().revision,
                    deadline: Instant::now() + Duration::from_secs(60),
                    command: Command::Play { index: 0 },
                },
                &mut permit,
            )
            .is_err()
    );
    assert_eq!(permit.calls, 1);
    assert_eq!(restored.snapshot().state, State::Stopped);
    assert_eq!(restored.sink().queued_bytes(), 0);
}

#[test]
fn json_control_cannot_supply_a_host_permission_or_free_url() {
    let mut engine = engine();
    let snapshot = engine.snapshot();
    for command in [
        serde_json::json!({
            "session": snapshot.session, "expected_revision": snapshot.queue_revision,
            "authorized": true, "command": {"operation": "play", "index": 0},
        }),
        serde_json::json!({
            "session": snapshot.session, "expected_revision": snapshot.queue_revision,
            "command": {"operation": "replace_queue", "sources": ["https://example.com/audio"]},
        }),
    ] {
        assert!(
            engine
                .command_bytes(&serde_json::to_vec(&command).unwrap())
                .is_err()
        );
    }
    assert_eq!(engine.snapshot().state, State::Stopped);
    assert_eq!(engine.render_next(1).unwrap(), Render::Idle);
}
