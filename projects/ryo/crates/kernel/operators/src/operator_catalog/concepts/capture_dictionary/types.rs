//! Selected capture slots and their dictionary identities.
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;

/// Reusable bytes copied from the dictionary before interning a new group.
#[derive(Default)]
pub(crate) struct CaptureSpelling(pub Vec<u8>);

/// Ordinal of a requested group in the authored pattern.
#[derive(Clone, Copy)]
pub(crate) struct SlotOrdinal(pub usize);
/// A worker's known match multiplicity and the interned group IDs in output order.
pub(crate) struct CapturedGroups {
    /// Number of matches, including patterns with no requested groups.
    pub matches: Count,
    /// Matching groups are dictionary identities rather than retained table cells.
    pub ids: Vec<TextId>,
}
