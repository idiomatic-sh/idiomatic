//! Mutable dictionary storage.

use crate::lookup::types::{FrozenDictionary, SymbolSlots, TextCount, TextId};
use std::sync::{Arc, OnceLock};

/// Writable suffix allocation owned by a live dictionary worker.
#[derive(Debug)]
pub(crate) enum OwnedSuffix {
    /// No private writes since creation or clear.
    Empty,
    /// Private or shared packed suffix storing worker additions.
    Allocated(Arc<SymbolSlots>),
}

/// Worker-owned additions over an immutable base.
#[derive(Debug)]
pub struct Dictionary {
    /// File origin retained by clear.
    pub(crate) base: FrozenDictionary,
    /// A read-only layer allocates its private suffix on its first write.
    pub(crate) own: OwnedSuffix,
    /// Lazily memoized immutable view of the active suffix, populated on share.
    pub(crate) published: PublishedView,
    /// Read prefix until clear (includes worker seeds that the public base excludes).
    pub(crate) prefix: ReadPrefix,
    /// Exclusive end of all addressable IDs, including reserved slots.
    pub(crate) next: TextCount,
}

/// Lazily memoized immutable view of the active suffix. Debug reports initialization without traversing the retained view.
pub(crate) struct PublishedView(pub OnceLock<FrozenDictionary>);

impl PublishedView {
    /// Create an uninitialized published view slot.
    pub(crate) const fn empty() -> Self {
        Self(OnceLock::new())
    }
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryBytes(pub Vec<u8>);

/// Contiguous buffer of interned text IDs written by batch interning.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextIds(pub Vec<TextId>);

/// Co-mutated dictionary and output ID buffer for [`super::interface::InternServicePort::intern_all`].
#[derive(Debug)]
pub struct InternBatch<'a> {
    /// Writable dictionary receiving newly interned spellings.
    pub words: &'a mut Dictionary,
    /// Output buffer receiving assigned text IDs in input order.
    pub ids: &'a mut TextIds,
}

impl TextIds {
    /// Create an empty text ID buffer.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

impl From<Vec<TextId>> for TextIds {
    fn from(value: Vec<TextId>) -> Self {
        Self(value)
    }
}

impl From<TextIds> for Vec<TextId> {
    fn from(value: TextIds) -> Self {
        value.0
    }
}

impl AsRef<[TextId]> for TextIds {
    fn as_ref(&self) -> &[TextId] {
        &self.0
    }
}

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
    pub reserved: Vec<TextId>,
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
