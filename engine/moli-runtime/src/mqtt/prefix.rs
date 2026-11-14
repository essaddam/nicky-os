//! Delivery positions for incomplete metadata only; no payloads or live events.
use super::{Frame, Result, ensure};
use moli_courtier::Message;
use moli_modules::wire::{CHUNK, MAX_COLD};
use ring::digest::{SHA256, digest};
use std::collections::BTreeMap;

struct Prefix {
    generation: String,
    catalogue: u32,
    total: u16,
    // Empty after completion. A subsequent snapshot starts a new prefix at 0.
    hashes: Vec<[u8; 32]>,
    complete: bool,
}
#[derive(Default)]
pub(super) struct Prefixes(BTreeMap<String, Prefix>);
impl Prefixes {
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn deliver(&mut self, message: &Message) -> Result<bool> {
        let Some(id) = message.topic.strip_prefix("moli/v1/meta/") else {
            return Ok(true);
        };
        let Frame::Describe {
            module,
            generation,
            catalogue,
            index,
            total,
            bytes,
            ..
        } = Frame::decode(&message.body)?
        else {
            anyhow::bail!("metadata frame required");
        };
        ensure!(
            module == id && moli_courtier::identifier(&generation) && catalogue > 0,
            "metadata identity"
        );
        ensure!(
            total > 0
                && usize::from(total) <= MAX_COLD / CHUNK
                && index < total
                && bytes.len() <= CHUNK,
            "metadata bounds"
        );
        if !self.0.contains_key(id) {
            // A late session has not received a prefix. Its snapshot restarts 0.
            if index != 0 {
                return Ok(false);
            }
            ensure!(self.0.len() < 32, "observer module bound");
            self.0.insert(
                id.to_owned(),
                Prefix {
                    generation: generation.clone(),
                    catalogue,
                    total,
                    hashes: Vec::new(),
                    complete: false,
                },
            );
        }
        let prefix = self.0.get_mut(id).expect("prefix inserted");
        if prefix.generation != generation || prefix.catalogue != catalogue {
            ensure!(index == 0, "metadata identity prefix");
            *prefix = Prefix {
                generation,
                catalogue,
                total,
                hashes: Vec::new(),
                complete: false,
            };
        }
        ensure!(prefix.total == total, "metadata total changed");
        if prefix.complete {
            ensure!(index == 0, "metadata completed suffix");
            prefix.complete = false;
        }
        let hash: [u8; 32] = digest(&SHA256, &message.body).as_ref().try_into()?;
        let index = usize::from(index);
        if let Some(previous) = prefix.hashes.get(index) {
            ensure!(previous == &hash, "metadata duplicate differs");
            return Ok(false);
        }
        ensure!(index == prefix.hashes.len(), "metadata delivery gap");
        prefix.hashes.push(hash);
        if prefix.hashes.len() == usize::from(total) {
            prefix.hashes = Vec::new();
            prefix.complete = true;
        }
        Ok(true)
    }
}
