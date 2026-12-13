//! Mutable dictionary storage.

use crate::lookup::types::{FrozenDictionary, SymbolSlots};

/// Worker-owned additions over an immutable base.
///
/// ```
/// use ryo_symbols::{FrozenDictionary, Intern, Lookup, TextBytes, TextLookup};
/// use ryo_symbols::{Dictionaries as _, DictionaryFactory, freeze};
///
/// let factory = DictionaryFactory::new(instrumentation::Off);
/// let mut words = factory.layer(&FrozenDictionary::default());
/// let name = TextBytes::from(&b"name"[..]);
/// let id = words.intern(name);
/// let base = freeze(words);
/// assert_eq!(base.find(name), TextLookup::Found(id));
/// assert_eq!(base.text(id), name);
/// ```
#[derive(Debug)]
pub struct Dictionary<I> {
    /// Worker measurements selected by the dictionary factory.
    pub(crate) instruments: I,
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

/// Concatenated spelling bytes stored inside a [`DictionarySnapshot`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DictionaryBytes(pub Vec<u8>);

/// Exclusive end byte offset of one slot inside [`DictionaryBytes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SlotEndOffset(pub u32);

/// Plain-data snapshot of a [`FrozenDictionary`] preserving exact slot order, spelling bytes,
/// and reserved (unindexed) slot identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionarySnapshot {
    /// Concatenated spelling bytes for every slot in ID order.
    pub bytes: DictionaryBytes,
    /// Exclusive end byte offset in `bytes` for each slot (`0..slot_count`).
    pub ends: Vec<SlotEndOffset>,
    /// Sorted unique reserved slot IDs excluded from ordinary lookup.
    pub reserved: Vec<crate::lookup::types::TextId>,
}

/// Why a [`DictionarySnapshot`] could not be restored into a [`FrozenDictionary`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictionaryRestoreFault {
    /// The slot count exceeds the `u32` `TextId` address space.
    SlotCountOverflow,
    /// Slot boundaries decreased, exceeded `bytes.len()`, or ended short of `bytes.len()`.
    InvalidBoundaries,
    /// A reserved slot ID was out of range, unsorted, or duplicated.
    InvalidReservedSlot,
    /// Two ordinary (non-reserved) slots carried identical spelling bytes.
    DuplicateOrdinarySpelling,
}

/// Worker dictionary operations with distinct costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DictionaryPoint {
    /// Find an ordinary ID or allocate a new one.
    Intern,
    /// Read an ordinary ID without mutation.
    Find,
    /// Publish a packed tail into the immutable history.
    Publish,
}
