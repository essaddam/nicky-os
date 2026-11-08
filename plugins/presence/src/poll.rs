//! One observation transition, shared by the live poller and synthetic tests.
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use moli_core::{Access, Device, DeviceId, Kind, PointSpec, Semantic, Value};
use moli_runtime::DriverCtx;

use super::{Config, Machine, Person, answering_at, mac};

pub(super) struct Poll {
    people: Vec<(DeviceId, Vec<String>)>,
    machines: Vec<(DeviceId, Ipv4Addr)>,
    wanted: HashSet<String>,
    seen: HashMap<String, Instant>,
    machines_seen: HashMap<Ipv4Addr, Instant>,
    started: Option<Instant>,
    away: Duration,
    off_after: Duration,
}

impl Poll {
    pub(super) fn new(config: &Config, ctx: &DriverCtx, started: Instant) -> Self {
        let people: Vec<_> = config
            .people
            .iter()
            .map(|person| {
                let id = ctx.device_id(&person.id);
                ctx.upsert_device(person_device(ctx, &id, person));
                ctx.set_availability(&id, false);
                (
                    id,
                    person
                        .macs
                        .iter()
                        .filter_map(|m| mac(m))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let machines = config
            .machines
            .iter()
            .map(|machine| {
                let id = ctx.device_id(&machine.id);
                ctx.upsert_device(machine_device(ctx, &id, machine));
                ctx.set_availability(&id, false);
                (id, machine.ip)
            })
            .collect();
        Self {
            wanted: people
                .iter()
                .flat_map(|(_, macs)| macs.iter().cloned())
                .collect(),
            people,
            machines,
            seen: HashMap::new(),
            machines_seen: HashMap::new(),
            started: Some(started),
            away: Duration::from_secs(config.away_after.saturating_mul(60)),
            off_after: Duration::from_secs(config.every.saturating_mul(2) + 5),
        }
    }

    pub(super) fn observe(&mut self, ctx: &DriverCtx, read: std::io::Result<String>, now: Instant) {
        let Ok(table) = read else {
            // No continuity can be inferred across an unreadable interval.
            // Discard private absence evidence, not the Hub's last samples.
            self.seen.clear();
            self.machines_seen.clear();
            self.started = None;
            for id in self
                .people
                .iter()
                .map(|(id, _)| id)
                .chain(self.machines.iter().map(|(id, _)| id))
            {
                ctx.set_availability(id, false);
            }
            return;
        };
        let started = *self.started.get_or_insert(now);
        for (ip, address) in answering_at(&table) {
            if self.machines.iter().any(|(_, target)| *target == ip) {
                self.machines_seen.insert(ip, now);
            }
            if self.wanted.contains(&address) {
                self.seen.insert(address, now);
            }
        }
        for (id, ip) in &self.machines {
            if let Some(on) = home_at(self.machines_seen.get(ip), now, started, self.off_after) {
                ctx.set_availability(id, true);
                ctx.set_state(id, "online", Value::Bool(on));
            }
        }
        for (id, macs) in &self.people {
            let last = macs.iter().filter_map(|m| self.seen.get(m)).max();
            if let Some(home) = home_at(last, now, started, self.away) {
                ctx.set_availability(id, true);
                ctx.set_state(id, "home", Value::Bool(home));
            }
        }
    }
}

fn home_at(last: Option<&Instant>, now: Instant, started: Instant, away: Duration) -> Option<bool> {
    match last {
        Some(t) => Some(now.duration_since(*t) < away),
        None if now.duration_since(started) < away => None,
        None => Some(false),
    }
}

fn person_device(ctx: &DriverCtx, id: &DeviceId, person: &Person) -> Device {
    Device {
        id: id.clone(),
        instance: ctx.instance().clone(),
        native_name: person.name.as_str().into(),
        manufacturer: Some("Moli".into()),
        model: Some("Présence".into()),
        description: None,
        native_room: None,
        members: Vec::new(),
        points: vec![PointSpec {
            key: "home".into(),
            label: "À la maison".into(),
            kind: Kind::Binary,
            access: Access {
                read: true,
                write: false,
            },
            unit: None,
            semantic: Semantic::Occupancy,
        }],
    }
}

fn machine_device(ctx: &DriverCtx, id: &DeviceId, machine: &Machine) -> Device {
    Device {
        id: id.clone(),
        instance: ctx.instance().clone(),
        native_name: machine.name.as_str().into(),
        manufacturer: Some("Moli".into()),
        model: Some("Machine".into()),
        description: Some(machine.ip.to_string().into()),
        native_room: None,
        members: Vec::new(),
        points: vec![PointSpec {
            key: "online".into(),
            label: "Allumée".into(),
            kind: Kind::Binary,
            access: Access {
                read: true,
                write: false,
            },
            unit: None,
            semantic: Semantic::Other,
        }],
    }
}
