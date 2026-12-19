//! Spelling ranges and the borrowed output row for one physical-source search.
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellWord, Count};

/// Whether the next byte continues a carriage-return/line-feed pair outside the searched interval.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FollowingByte {
    /// The next byte completes a CRLF pair.
    LineFeed,
    /// The interval ends at EOF or before a different byte.
    Other,
}

/// A validated source interval with its encounter-order line annotation.
#[derive(Debug, Clone, Copy)]
pub struct SourceInterval<'a> {
    /// Absolute byte offset of the first searched byte.
    pub start: Count,
    /// Source bytes in the checked interval.
    pub text: TextBytes<'a>,
    /// Byte classification immediately beyond the interval.
    pub following: FollowingByte,
    /// Starting source line.
    pub line: CellWord,
}

/// The writer's complete reusable row. Only its suffix changes between matches of one input.
#[derive(Debug)]
pub struct OccurrenceRow<'a> {
    /// Complete destination row including the input columns.
    pub fields: &'a mut [CellWord],
    /// Number of occupied input columns.
    pub prefix: Count,
}
