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
    /// File origin retained by clear.
    pub(crate) base: FrozenDictionary,
    /// A read-only layer allocates its private suffix on its first write.
    pub(crate) own: Option<std::sync::Arc<SymbolSlots>>,
    /// Read prefix until clear (includes worker seeds that the public base excludes).
    pub(crate) prefix: ReadPrefix,
    /// Exclusive end of all addressable IDs, including reserved slots.
    pub(crate) next: crate::lookup::types::TextCount,
}

/// Readable shared spelling prefix for a worker.
#[derive(Debug)]
pub(crate) enum ReadPrefix {
    /// The original file table already holds the readable prefix.
    Base,
    /// A worker seed or previously published worker suffix.
    Frozen(FrozenDictionary),
}

/// Which public operation reports a full dictionary.
#[derive(Clone, Copy)]
pub(super) enum SlotOperation {
    /// Ordinary interning.
    Intern,
    /// An unindexed reservation.
    Reserve,
}
