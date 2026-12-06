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
pub struct FrozenDictionary(pub(crate) Arc<Words>);

/// The i-th slot ends at ends[i]. Only ordinary slot numbers enter the lookup table.
#[derive(Debug, Default, Clone)]
pub(crate) struct Words {
    /// Contiguous storage for all slot spellings.
    pub(crate) bytes: Vec<u8>,
    /// Exclusive ends of slots, including reserved slots.
    pub(crate) ends: Vec<usize>,
    /// Membership index for ordinary slots only.
    pub(crate) ordinary: HashTable<u32>,
}
