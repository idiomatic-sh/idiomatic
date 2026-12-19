//! The TOML row and its value status remain associated across a partial read.
use crate::domain::model::types::Readability;
use ryo_language::EntryRow;

/// An entry remains visible even when its value was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DocumentEntry {
    /// The key and any readable value cells.
    pub(crate) row: EntryRow,
    /// Whether the entry supplies a readable TOML value.
    pub(crate) readability: Readability,
}
