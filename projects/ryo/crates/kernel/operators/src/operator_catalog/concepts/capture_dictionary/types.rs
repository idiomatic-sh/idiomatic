//! Selected capture slots and their dictionary identities.
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;

/// Reusable bytes copied from the dictionary before interning a new group.
#[derive(Debug, Default)]
pub(crate) struct CaptureSpelling(pub Vec<u8>);

/// Ordinal of a requested group in the authored pattern.
#[derive(Debug, Clone, Copy)]
pub struct SlotOrdinal(pub usize);
/// A worker's known match multiplicity and the interned group IDs in output order.
#[derive(Debug)]
pub struct CapturedGroups {
    /// Number of matches, including patterns with no requested groups.
    pub matches: Count,
    /// Matching groups are dictionary identities rather than retained table cells.
    pub ids: Vec<TextId>,
}

/// Whether a path spelling was available for matching.
#[derive(Debug)]
pub enum CaptureLookup {
    /// The input is absent or is not UTF-8.
    Unavailable,
    /// A valid spelling was examined, possibly yielding zero matches.
    Examined(CapturedGroups),
}
