//! Dictionary identifiers, byte views and shared storage.
#![expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "services within the crate share storage whose layout stays private to external callers"
)]

use hashbrown::HashTable;
use std::sync::Arc;

/// Dense slot in one dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextId(pub(crate) u32);

impl From<u32> for TextId {
    fn from(id: u32) -> Self {
        Self(id)
    }
}

impl From<TextId> for u32 {
    fn from(id: TextId) -> Self {
        id.0
    }
}

/// Exclusive end of the addressable slots, including reserved entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextCount(pub(crate) u64);

impl From<u64> for TextCount {
    fn from(count: u64) -> Self {
        Self(count)
    }
}

impl From<TextCount> for u64 {
    fn from(count: TextCount) -> Self {
        count.0
    }
}

/// Borrowed spelling, which may contain arbitrary bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextBytes<'a>(pub(crate) &'a [u8]);

impl<'a> From<&'a [u8]> for TextBytes<'a> {
    fn from(text: &'a [u8]) -> Self {
        Self(text)
    }
}

impl<'a> From<TextBytes<'a>> for &'a [u8] {
    fn from(text: TextBytes<'a>) -> Self {
        text.0
    }
}

/// Result of an ordinary spelling lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextLookup {
    /// Existing ordinary ID.
    Found(TextId),
    /// This spelling has no ordinary ID.
    Missing,
}

/// Whether two frozen handles reference the same body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BodyMatch {
    /// Different bodies, possibly with equal contents.
    Separate,
    /// The handles share a body.
    Shared,
}

/// Immutable dictionary. Cloning shares its backing storage.
///
/// `the_layout_cannot_be_reached`
///
/// ```compile_fail,E0616
/// use ryo_symbols::FrozenDictionary;
/// let _ = FrozenDictionary::default().0;
/// ```
#[derive(Debug, Default, Clone)]
pub struct FrozenDictionary(pub(crate) Arc<SymbolSnapshot>);

/// A single immutable packed dictionary or a lookup index over shared packed segments.
#[derive(Debug, Default)]
pub(crate) enum SymbolSnapshot {
    /// A dictionary with no assigned slots.
    #[default]
    Empty,
    /// A single packed spelling segment and its ordinary index.
    Packed(Arc<SymbolSlots>),
    /// One lookup index for independently retained spelling segments.
    Joined {
        /// Parts in ascending ID order.
        parts: Vec<SymbolPart>,
        /// Search every part with a single ordinary membership probe.
        ordinary: HashTable<SymbolAddress>,
        /// Exclusive end including reserved slots.
        count: TextCount,
    },
}

/// Starting ID and retained bytes of one segment.
#[derive(Clone, Debug)]
pub(crate) struct SymbolPart {
    /// First global ID in this part.
    pub(crate) first: TextId,
    /// Shared packed bytes, ends and local ordinary membership.
    pub(crate) slots: Arc<SymbolSlots>,
}

/// Address of an indexed ordinary slot in a joined snapshot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SymbolAddress {
    /// Index of the part that owns the bytes.
    pub(crate) part: SymbolPartNumber,
    /// Local ID within that part.
    pub(crate) slot: TextId,
}

/// Index into a joined snapshot's retained parts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SymbolPartNumber(pub(crate) usize);

/// Exclusive end of a spelling in packed byte storage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpellingEnd(pub(crate) usize);

/// Contiguous bytes in one mutable or frozen spelling buffer.
#[derive(Clone, Debug, Default)]
pub(crate) struct PackedSpellings(pub(crate) Vec<u8>);

/// Hash a spelling once and reuse the result for probing and insertion.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpellingHash(pub(crate) u64);

/// One packed buffer, its exclusive ends and its ordinary membership index.
#[derive(Debug, Default, Clone)]
pub(crate) struct SymbolSlots {
    /// All spellings appended in local ID order.
    pub(crate) bytes: PackedSpellings,
    /// Exclusive byte end for each ID.
    pub(crate) ends: Vec<SpellingEnd>,
    /// IDs visible to find by spelling.
    pub(crate) ordinary: HashTable<TextId>,
}
