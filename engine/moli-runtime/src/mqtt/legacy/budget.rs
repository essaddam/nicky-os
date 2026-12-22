//! The facade's installation account (admission model v6.2, § 3 and § 4).
//!
//! `BudgetBook` (N1) holds the facade's maximum, the global consumption and
//! one local account per source. A reservation checks the local and the
//! global ceilings in one critical section, then increments both: no state
//! in between is ever visible. The lock is a leaf: nothing is allocated,
//! formatted, notified or locked while it is held.
//!
//! A `Charge` (N5) is carried by the charged object and releases its amount
//! when it is dropped: the last real possession frees the memory.

use std::sync::{Arc, Mutex, PoisonError};

/// At most 32 sources (`mqtt/mod.rs` bound on facade sources).
pub(crate) const MAX_SOURCES: usize = 32;

/// Why a reservation was refused (§ 3.3). Either way the requesting source
/// is the one isolated; no other holder is designated or purged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    /// The source would exceed its local maximum.
    LocalCeiling,
    /// The source is under its local maximum, the installation's is short.
    CommonCeiling,
    /// `u64` arithmetic would overflow: refused without rounding.
    Arithmetic,
    /// The source slot does not exist.
    UnknownSource,
}

/// A refused reservation, fixed size: it fills the incident cell without
/// allocating (§ 3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) cause: Cause,
    pub(crate) cost: u64,
    pub(crate) local_free: u64,
    pub(crate) global_free: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Account {
    max: u64,
    used: u64,
}

#[derive(Debug)]
struct Book {
    global: Account,
    locals: [Account; MAX_SOURCES],
}

/// N1: maximum, global consumption and the fixed table of local accounts.
#[derive(Debug)]
pub(crate) struct BudgetBook(Mutex<Book>);

/// Where a charge was paid: one source (local and global) or the facade
/// itself (global only, § 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Payer {
    Source(usize),
    Common,
}

impl BudgetBook {
    /// `global` is the facade's maximum; each source gets `local` (the
    /// maxima are never reserved in advance: only consumption is counted).
    pub(crate) fn new(global: u64, locals: &[u64]) -> Arc<Self> {
        let mut book = Book {
            global: Account {
                max: global,
                used: 0,
            },
            locals: [Account::default(); MAX_SOURCES],
        };
        for (slot, max) in book.locals.iter_mut().zip(locals) {
            slot.max = *max;
        }
        Arc::new(Self(Mutex::new(book)))
    }

    /// Without configured maxima: everything is counted, nothing refused.
    pub(crate) fn unbounded() -> Arc<Self> {
        Self::new(u64::MAX, &[u64::MAX; MAX_SOURCES])
    }

    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reserves `cost` for `payer`, before the first allocation of the
    /// operation it pays for.
    pub(crate) fn reserve(self: &Arc<Self>, payer: Payer, cost: u64) -> Result<Charge, Refusal> {
        self.take(payer, cost)?;
        Ok(Charge {
            book: self.clone(),
            payer,
            amount: cost,
        })
    }

    fn take(&self, payer: Payer, cost: u64) -> Result<(), Refusal> {
        let mut book = self.book();
        let global_free = book.global.max.saturating_sub(book.global.used);
        let refuse = |cause, local_free| Refusal {
            cause,
            cost,
            local_free,
            global_free,
        };
        let local = match payer {
            Payer::Common => None,
            Payer::Source(index) => Some(
                *book
                    .locals
                    .get(index)
                    .ok_or_else(|| refuse(Cause::UnknownSource, 0))?,
            ),
        };
        let local_free = local.map_or(u64::MAX, |l| l.max.saturating_sub(l.used));
        let global_used = book
            .global
            .used
            .checked_add(cost)
            .ok_or_else(|| refuse(Cause::Arithmetic, local_free))?;
        let local_used = match local {
            None => None,
            Some(l) => Some(
                l.used
                    .checked_add(cost)
                    .ok_or_else(|| refuse(Cause::Arithmetic, local_free))?,
            ),
        };
        if let (Some(l), Some(used)) = (local, local_used)
            && used > l.max
        {
            return Err(refuse(Cause::LocalCeiling, local_free));
        }
        if global_used > book.global.max {
            return Err(refuse(Cause::CommonCeiling, local_free));
        }
        book.global.used = global_used;
        if let (Payer::Source(index), Some(used)) = (payer, local_used) {
            book.locals[index].used = used;
        }
        Ok(())
    }

    fn give(&self, payer: Payer, amount: u64) {
        let mut book = self.book();
        book.global.used = book.global.used.saturating_sub(amount);
        if let Payer::Source(index) = payer
            && let Some(local) = book.locals.get_mut(index)
        {
            local.used = local.used.saturating_sub(amount);
        }
    }

    /// (global used, local used of `source`).
    #[cfg(test)]
    pub(crate) fn used(&self, source: usize) -> (u64, u64) {
        let book = self.book();
        (
            book.global.used,
            book.locals.get(source).map_or(0, |l| l.used),
        )
    }
}

/// N5: a reservation carried by the charged object. Moving the object moves
/// the charge; only its real drop releases it (§ 4).
#[derive(Debug)]
pub(crate) struct Charge {
    book: Arc<BudgetBook>,
    payer: Payer,
    amount: u64,
}

impl Charge {
    pub(crate) fn amount(&self) -> u64 {
        self.amount
    }
    /// A container grows: reserve the difference first (refused growth
    /// leaves the charge and the container as they were).
    pub(crate) fn grow(&mut self, delta: u64) -> Result<(), Refusal> {
        self.book.take(self.payer, delta)?;
        self.amount += delta;
        Ok(())
    }
    /// A container shrinks: release the difference at once (a pure release
    /// path never reserves, P4).
    pub(crate) fn shrink(&mut self, delta: u64) {
        let delta = delta.min(self.amount);
        self.book.give(self.payer, delta);
        self.amount -= delta;
    }
    /// Sets the charge to `amount`, growing (may refuse) or shrinking.
    pub(crate) fn set(&mut self, amount: u64) -> Result<(), Refusal> {
        if amount > self.amount {
            self.grow(amount - self.amount)
        } else {
            self.shrink(self.amount - amount);
            Ok(())
        }
    }
    /// A new reservation for the same payer.
    pub(crate) fn sibling(&self, cost: u64) -> Result<Charge, Refusal> {
        self.book.reserve(self.payer, cost)
    }
    /// Moves `amount` (at most the whole charge) into a new charge of the
    /// same payer: a transfer inside a source, infallible, the book unchanged.
    pub(crate) fn split(&mut self, amount: u64) -> Charge {
        let amount = amount.min(self.amount);
        self.amount -= amount;
        Charge {
            book: self.book.clone(),
            payer: self.payer,
            amount,
        }
    }
    /// Takes over `other`'s amount (same book and payer): infallible.
    pub(crate) fn absorb(&mut self, mut other: Charge) {
        debug_assert!(Arc::ptr_eq(&self.book, &other.book) && self.payer == other.payer);
        self.amount = self
            .amount
            .saturating_add(std::mem::take(&mut other.amount));
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.book.give(self.payer, self.amount);
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
