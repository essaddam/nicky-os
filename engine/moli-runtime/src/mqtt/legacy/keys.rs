//! Native keys stay private to DriverCtx; the wire alphabet is collision checked.
use super::budget::Charge;
use super::cost;
use anyhow::{Result, ensure};
use std::collections::BTreeMap;

const ESCAPE: &str = "_v7_";
/// An escaped key: `ESCAPE` and 60 hexadecimal digits.
const ESCAPED: usize = ESCAPE.len() + 60;

#[derive(Debug, Default)]
pub(super) struct Keys {
    native: BTreeMap<String, String>,
    wire: BTreeMap<String, String>,
}
impl Keys {
    /// R4: a new pair is paid on `charge` (H4) before any copy; a refused or
    /// colliding pair creates nothing and releases what it reserved. The
    /// mappings are never purged (history), so a non-empty map has its root.
    pub fn encode(&mut self, key: &str, charge: &mut Charge) -> Result<String> {
        if let Some(encoded) = self.native.get(key) {
            return Ok(encoded.clone());
        }
        let plain = moli_modules::wire::point_key(key) && !key.starts_with(ESCAPE);
        let len = if plain { key.len() } else { ESCAPED };
        let root = if self.native.is_empty() {
            2 * cost::root::<String, String>()
        } else {
            0
        };
        // Two copies of each side, one slot in each map.
        let pair = cost::bytes(2 * (key.len() + len)) + 2 * cost::slot::<String, String>() + root;
        charge
            .grow(pair)
            .map_err(|refusal| anyhow::anyhow!("facade key refused: {:?}", refusal.cause))?;
        let encoded = self.insert(key, plain);
        if encoded.is_err() {
            charge.shrink(pair);
        }
        encoded
    }
    fn insert(&mut self, key: &str, plain: bool) -> Result<String> {
        let encoded = if plain {
            key.to_owned()
        } else {
            use std::fmt::Write as _;
            let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
            let mut hex = String::new();
            for byte in digest.as_ref() {
                write!(hex, "{byte:02x}")?;
            }
            format!("{ESCAPE}{}", &hex[..60])
        };
        // Collision rejection makes the admitted mapping injective, including
        // adversarial keys. A digest is never treated as proof of uniqueness.
        ensure!(
            self.wire.get(&encoded).is_none_or(|native| native == key),
            "native point key collision"
        );
        self.native.insert(key.to_owned(), encoded.clone());
        self.wire.insert(encoded.clone(), key.to_owned());
        Ok(encoded)
    }
    pub fn decode(&self, key: &str) -> Option<&str> {
        self.wire.get(key).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn charge() -> Charge {
        super::super::budget::BudgetBook::unbounded()
            .reserve(super::super::budget::Payer::Source(0), 0)
            .unwrap()
    }
    #[test]
    fn legacy_keys_are_stable_reversible_and_injective() {
        let mut keys = Keys::default();
        let mut charge = charge();
        let mut encoded = std::collections::BTreeSet::new();
        for native in [
            "on",
            "color.x",
            "color/x",
            "a..b",
            ".",
            "",
            "é",
            "_v7_reserved",
            &"x".repeat(200),
        ] {
            let wire = keys.encode(native, &mut charge).unwrap();
            assert!(moli_modules::wire::point_key(&wire));
            assert!(encoded.insert(wire.clone()));
            assert_eq!(keys.encode(native, &mut charge).unwrap(), wire);
            assert_eq!(keys.decode(&wire), Some(native));
        }
        assert_eq!(keys.encode("color.x", &mut charge).unwrap(), "color.x");
    }
    /// R4 (M3): a wire key pays 4 × len, an escaped key 2 × len + 2 × 64,
    /// each with a slot in both maps and both roots on the first pair; a
    /// known key pays nothing more.
    #[test]
    fn legacy_a_new_pair_is_paid_before_it_exists() {
        let (slot, root) = (
            cost::slot::<String, String>(),
            cost::root::<String, String>(),
        );
        let mut keys = Keys::default();
        let mut charge = charge();
        keys.encode("on", &mut charge).unwrap();
        assert_eq!(charge.amount(), 4 * 2 + 2 * slot + 2 * root);
        keys.encode("on", &mut charge).unwrap();
        assert_eq!(charge.amount(), 4 * 2 + 2 * slot + 2 * root);
        keys.encode("color/x", &mut charge).unwrap();
        assert_eq!(
            charge.amount(),
            4 * 2 + 2 * 7 + 2 * 64 + 4 * slot + 2 * root
        );
    }
    #[test]
    fn legacy_key_collision_is_refused_instead_of_aliasing() {
        let mut keys = Keys::default();
        let mut charge = charge();
        keys.wire.insert("on".into(), "another".into());
        assert!(keys.encode("on", &mut charge).is_err());
        assert!(!keys.native.contains_key("on"));
        assert_eq!(charge.amount(), 0, "a refused pair keeps nothing");
        let book = super::super::budget::BudgetBook::new(u64::MAX, &[10]);
        let mut small = book
            .reserve(super::super::budget::Payer::Source(0), 0)
            .unwrap();
        assert!(Keys::default().encode("on", &mut small).is_err());
        assert_eq!(book.used(0), (0, 0));
    }
}
