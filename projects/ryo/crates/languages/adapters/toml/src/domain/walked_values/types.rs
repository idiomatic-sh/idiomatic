//! The TOML row and its value status remain associated across a partial read.
use crate::domain::model::types::Readability;
use ryo_language::EntryRow;
use ryo_language::Position;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;

/// An entry remains visible even when its value was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DocumentEntry {
    /// The key and any readable value cells.
    pub(crate) row: EntryRow,
    /// Whether the entry supplies a readable TOML value.
    pub(crate) readability: Readability,
}

/// One TOML string value row or an undecoded string token requiring a partial report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StringLiteralCandidate {
    /// String value decoded cleanly into a row.
    Row(StringLiteralRow),
    /// String token had no recorded decoding and produces a partial result.
    Undecoded,
}

/// Interned symbol of a decoded TOML token, if the parser recorded a decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedSymbol {
    /// Token had a decoded spelling interned under this symbol.
    Interned(Symbol),
    /// Token had no recorded decoding.
    Unrecorded,
}

/// Syntax tree position of an entry or element value, if present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValuePosition {
    /// Value sits at this syntax tree position.
    At(Position),
    /// Entry opens a mapping and has no direct scalar value node.
    Absent,
}
