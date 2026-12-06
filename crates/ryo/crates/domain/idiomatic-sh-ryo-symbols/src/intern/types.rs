//! Mutable dictionary storage.
#![expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "services within the crate share storage whose layout stays private to external callers"
)]

use crate::lookup::types::{FrozenDictionary, SymbolSlots};

/// Worker-owned additions over an immutable base.
///
/// ```
/// use ryo_symbols::{FrozenDictionary, Intern, Lookup, TextBytes, TextLookup};
/// use ryo_symbols::intern::service::{freeze, layer};
///
/// let mut words = layer(&FrozenDictionary::default());
/// let name = TextBytes::from(&b"name"[..]);
/// let id = words.intern(name);
/// let base = freeze(words);
/// assert_eq!(base.find(name), TextLookup::Found(id));
/// assert_eq!(base.text(id), name);
/// ```
#[derive(Debug)]
pub struct Dictionary {
    /// Shared frozen prefix.
    pub(crate) base: FrozenDictionary,
    /// Writable suffix.
    pub(crate) own: std::sync::Arc<SymbolSlots>,
    /// A new worker protects the supplied seed from its own size-class consolidations.
    pub(super) origin: PrefixOrigin,
    /// Most recent immutable view, promoted to the read prefix before a subsequent write.
    pub(crate) snapshot: std::sync::OnceLock<FrozenDictionary>,
    /// Read prefix until clear (includes worker seeds that the public base excludes).
    pub(crate) prefix: FrozenDictionary,
}

/// Which public operation reports a full dictionary.
#[derive(Clone, Copy)]
pub(super) enum SlotOperation {
    /// Ordinary interning.
    Intern,
    /// An unindexed reservation.
    Reserve,
}

/// A worker's initial seed stays outside subsequent private index consolidation.
#[derive(Clone, Copy, Debug)]
pub(super) enum PrefixOrigin {
    /// Supplied by layer or seeded, or reinstated by clear.
    WorkerSeed,
    /// Promoted after this worker published its own edits.
    LocalSnapshot,
}
