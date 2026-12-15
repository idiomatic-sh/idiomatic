//! Borrowed pattern fragments, path fragments and the slot coordinates they produce.
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;
use std::ops::Range;

/// The unconsumed suffix of an authored capture pattern.
#[derive(Clone, Copy)]
pub(super) struct PatternFragment<'a>(pub &'a str);
/// A validated UTF-8 portion of the file or dictionary path.
#[derive(Clone, Copy, Default)]
pub(super) struct PathFragment<'a>(pub &'a str);
/// A match interval at character boundaries in the complete input spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SlotRange(pub Range<usize>);
/// Ordinal of a requested group in the authored pattern.
#[derive(Clone, Copy)]
pub(super) struct SlotOrdinal(pub usize);
/// A worker's known match multiplicity and the interned group IDs in output order.
pub(super) struct CapturedGroups {
    /// Number of matches, including patterns with no requested groups.
    pub matches: Count,
    /// Matching groups are dictionary identities rather than retained table cells.
    pub ids: Vec<TextId>,
}
