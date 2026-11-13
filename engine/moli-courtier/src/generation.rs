//! Connection fence for the single, authenticated generation replacement.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Admission {
    Forward,
    Ignore,
    ForwardThenClose,
}

struct Candidate {
    generation: String,
    catalogue: u32,
    deadline: Instant,
    next: u64,
    total: Option<u64>,
}
pub(super) struct Generation {
    current: String,
    catalogue: Option<u32>,
    used: BTreeSet<String>,
    candidate: Option<Candidate>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    v: u8,
    kind: String,
    module: String,
    generation: String,
    next_generation: String,
    catalogue: u32,
}
impl Generation {
    pub fn new(generation: &str) -> Self {
        Self {
            current: generation.to_owned(),
            catalogue: None,
            used: BTreeSet::from([generation.to_owned()]),
            candidate: None,
        }
    }
    pub fn last_announced(&self) -> &str {
        self.candidate
            .as_ref()
            .map_or(self.current.as_str(), |next| next.generation.as_str())
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.candidate.as_ref().map(|next| next.deadline)
    }

    pub fn admit(&mut self, module: &str, frame: &Value) -> Result<Admission> {
        let generation = frame["generation"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("generation missing"))?;
        ensure!(crate::identifier(generation), "invalid generation");
        let kind = frame["kind"].as_str().unwrap_or_default();
        if let Some(candidate) = &mut self.candidate {
            ensure!(
                Instant::now() < candidate.deadline,
                "generation transition expired"
            );
            if kind == "replace" {
                return Ok(Admission::Ignore);
            }
            if kind != "describe" {
                // The Hub must see a live interleaving, especially an occurrence,
                // so it can publish the contract's discontinuity before lost.
                return Ok(Admission::ForwardThenClose);
            }
            ensure!(
                generation == candidate.generation
                    && frame["module"] == module
                    && frame["catalogue"].as_u64() == Some(u64::from(candidate.catalogue)),
                "foreign candidate description"
            );
            let total = frame["total"]
                .as_u64()
                .ok_or_else(|| anyhow::anyhow!("description total missing"))?;
            ensure!(
                (1..=32).contains(&total)
                    && candidate.total.is_none_or(|known| known == total)
                    && frame["index"].as_u64() == Some(candidate.next),
                "candidate description gap"
            );
            ensure!(
                frame["b64"]
                    .as_str()
                    .is_some_and(|bytes| bytes.len() <= 2732),
                "candidate description bound"
            );
            candidate.total = Some(total);
            candidate.next += 1;
            if candidate.next == total {
                let ready = self.candidate.take().expect("candidate exists");
                self.current = ready.generation;
                self.catalogue = Some(ready.catalogue);
            }
            return Ok(Admission::Forward);
        }
        if generation != self.current {
            ensure!(
                self.used.contains(generation),
                "spontaneous connection generation change"
            );
            return Ok(Admission::Ignore);
        }
        if kind == "replace" {
            return self.replace(module, frame);
        }
        if let Some(catalogue) = frame["catalogue"].as_u64() {
            let catalogue = u32::try_from(catalogue)?;
            ensure!(
                catalogue > 0 && self.catalogue.is_none_or(|old| old == catalogue),
                "spontaneous catalogue change"
            );
            self.catalogue = Some(catalogue);
        }
        Ok(Admission::Forward)
    }

    fn replace(&mut self, module: &str, frame: &Value) -> Result<Admission> {
        let replace: Replace = serde_json::from_value(frame.clone())?;
        ensure!(
            replace.v == 1
                && replace.kind == "replace"
                && replace.module == module
                && replace.generation == self.current,
            "invalid replacement owner"
        );
        if self.used.contains(&replace.next_generation) {
            return Ok(Admission::Ignore);
        }
        if self.catalogue.and_then(|old| old.checked_add(1)) != Some(replace.catalogue)
            || self.used.len() >= 129
        {
            return Ok(Admission::Ignore);
        }
        ensure!(
            replace.next_generation.len() == 32
                && replace
                    .next_generation
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit()),
            "replacement nonce required"
        );
        self.used.insert(replace.next_generation.clone());
        self.candidate = Some(Candidate {
            generation: replace.next_generation,
            catalogue: replace.catalogue,
            deadline: Instant::now() + Duration::from_secs(2),
            next: 0,
            total: None,
        });
        Ok(Admission::Forward)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn initial() -> Generation {
        let mut state = Generation::new("old");
        state
            .admit(
                "one",
                &serde_json::json!({"kind":"describe","generation":"old","catalogue":1}),
            )
            .unwrap();
        state
    }
    fn replacement() -> Value {
        serde_json::json!({"v":1,"kind":"replace","module":"one","generation":"old","next_generation":"0123456789abcdef0123456789abcdef","catalogue":2})
    }
    fn part(index: u64, total: u64) -> Value {
        serde_json::json!({"v":1,"kind":"describe","module":"one","generation":"0123456789abcdef0123456789abcdef","catalogue":2,"index":index,"total":total,"b64":"e30="})
    }
    #[test]
    fn only_contiguous_announced_description_opens_a_new_generation() {
        let mut state = initial();
        assert_eq!(
            state.admit("one", &replacement()).unwrap(),
            Admission::Forward
        );
        let deadline = state.deadline();
        assert_eq!(
            state.admit("one", &replacement()).unwrap(),
            Admission::Ignore
        );
        assert_eq!(state.deadline(), deadline);
        assert_eq!(state.last_announced(), "0123456789abcdef0123456789abcdef");
        state.admit("one", &part(0, 2)).unwrap();
        state.admit("one", &part(1, 2)).unwrap();
        assert!(state.deadline().is_none());
        assert_eq!(
            state
                .admit(
                    "one",
                    &serde_json::json!({"kind":"seen","generation":"old"})
                )
                .unwrap(),
            Admission::Ignore
        );
    }
    #[test]
    fn gap_expiry_interleaving_and_spontaneous_change_are_fenced() {
        let mut state = initial();
        assert!(state.admit("one", &part(0, 1)).is_err());
        state.admit("one", &replacement()).unwrap();
        assert!(state.admit("one", &part(1, 2)).is_err());
        assert_eq!(
            state
                .admit(
                    "one",
                    &serde_json::json!({"kind":"occur","generation":"old"})
                )
                .unwrap(),
            Admission::ForwardThenClose
        );
        state.candidate.as_mut().unwrap().deadline = Instant::now();
        assert!(state.admit("one", &part(0, 1)).is_err());
    }
}
