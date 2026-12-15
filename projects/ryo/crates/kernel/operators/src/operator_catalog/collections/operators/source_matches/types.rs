//! Spelling ranges and the borrowed output row for one physical-source search.

/// Whether the next byte continues a carriage-return/line-feed pair outside the searched interval.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum FollowingByte {
    /// The next byte completes a CRLF pair.
    LineFeed,
    /// The interval ends at EOF or before a different byte.
    Other,
}

/// A validated source interval with its encounter-order line annotation.
#[derive(Clone, Copy)]
pub(super) struct Search<'a> {
    /// Absolute byte offset of the first searched byte.
    pub start: ryo_table::table::types::Count,
    /// Source bytes in the checked interval.
    pub text: ryo_symbols::lookup::types::TextBytes<'a>,
    /// Byte classification immediately beyond the interval.
    pub following: FollowingByte,
    /// Starting source line.
    pub line: ryo_table::table::types::CellWord,
}

/// Platform-sized offsets returned by a byte matcher before absolute u32 span validation.
pub(super) struct MatchRange(pub std::ops::Range<usize>);

/// The writer's complete reusable row. Only its suffix changes between matches of one input.
pub(super) struct OccurrenceRow<'a> {
    /// Complete destination row including the input columns.
    pub fields: &'a mut [ryo_table::table::types::CellWord],
    /// Number of occupied input columns.
    pub prefix: ryo_table::table::types::Count,
}
