//! Plain data types for decoded answer rows, skips, unknowns, and tabular projections.

use super::constants::DEFAULT_ROW_LIMIT;
use crate::domain::admit::types::FlagState;
use core::fmt;
use ryo_language::FilePath;
use ryo_plan::RuleId;
use ryo_relations::NodeId;
use ryo_table::{ByteSpan, ColumnName, RowCount};
use ryo_tree::Place;

/// One decoded non-null cell value inside an emitted row or tabular cell.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cell {
    /// Repository-relative file path.
    File(FilePath),
    /// Syntax node identity.
    Node(NodeId),
    /// Byte span in a source file.
    Span(ByteSpan),
    /// Decoded UTF-8 symbol or text value.
    Symbol(String),
    /// Signed 64-bit integer.
    Number(i64),
    /// Boolean flag state.
    Flag(FlagState),
}

impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => f.write_str(path.as_ref()),
            Self::Node(node) => write!(f, "{}", u64::from(*node)),
            Self::Span(span) => write!(f, "{}..{}", u32::from(span.start), u32::from(span.end)),
            Self::Symbol(text) => f.write_str(text.as_str()),
            Self::Number(number) => write!(f, "{number}"),
            Self::Flag(flag) => write!(f, "{flag}"),
        }
    }
}

/// Decoded value slot: either a present [`Cell`] or absent (`Nothing`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// Present typed cell value.
    Value(Cell),
    /// Absent (null or unprojected) slot.
    #[default]
    Nothing,
}

/// Deduplication identity of an emitted row within its rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowKey(pub Vec<Slot>);

/// One named column cell emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmittedColumn {
    /// Projected column name.
    pub name: ColumnName,
    /// Decoded cell value or `Slot::Nothing`.
    pub value: Slot,
}

/// One decoded row emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmittedRow {
    /// Identifier of the rule that emitted this row.
    pub rule: RuleId,
    /// Decoded subject value.
    pub subject: Slot,
    /// Deduplication key among the rule's emitted rows.
    pub key: RowKey,
    /// Source coordinate (`Place::At` or `Place::Missing`).
    pub place: Place,
    /// Named projected columns in emit schema order.
    pub columns: Vec<EmittedColumn>,
}

/// Why a rule was skipped on a file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkipReason {
    /// Syntax recovery rejected the file under `AcceptedSyntax` applicability.
    SyntaxError,
    /// No linked language claimed the file.
    UnclaimedLanguage,
    /// Glob include/exclude selection omitted the file.
    ExcludedByGlob,
    /// Other diagnostic skip explanation.
    Other(String),
}

/// Record of a rule skipped on a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// Rule identifier.
    pub rule: RuleId,
    /// Repository-relative file path.
    pub path: FilePath,
    /// Why the rule was skipped.
    pub reason: SkipReason,
}

/// Record of a file or repository scope a rule could not completely judge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// Rule identifier.
    pub rule: RuleId,
    /// Repository-relative file path (or empty path for repository scope).
    pub path: FilePath,
    /// Partial-read explanation.
    pub reason: String,
}

/// Maximum number of rows retained in a tabular `rows` report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowLimit(pub usize);

impl Default for RowLimit {
    #[inline]
    fn default() -> Self {
        Self(DEFAULT_ROW_LIMIT)
    }
}

impl From<usize> for RowLimit {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<RowLimit> for usize {
    #[inline]
    fn from(value: RowLimit) -> Self {
        value.0
    }
}

/// Whether a `rows` invocation executes one query or several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryPlurality {
    /// Exactly one query (refusals omit rule prefix and table omits leading `rule` column).
    One,
    /// Two or more queries (refusals prefix the rule identifier and table prefixes `rule` column).
    Several,
}

/// One row of a finished tabular `rows` projection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabularRow {
    /// Ordered cell slots matching the report's columns.
    pub cells: Vec<Slot>,
}

/// Finished tabular projection produced from decoded emitted rows and checked headings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectedTable {
    /// Ordered column headings (`[rule,] <unioned headings...>, line, column`).
    pub columns: Vec<String>,
    /// Retained rows capped at `limit`.
    pub rows: Vec<TabularRow>,
    /// Total rows emitted before truncation.
    pub total: RowCount,
    /// Rows retained after applying `limit`.
    pub shown: RowCount,
}

/// Result of decoding one `RuleAnswer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecodedAnswer {
    /// Decoded emitted rows.
    pub rows: Vec<EmittedRow>,
    /// Skipped file entries.
    pub skipped: Vec<Skipped>,
    /// Partial-evidence unknowns.
    pub unknowns: Vec<Unknown>,
}
