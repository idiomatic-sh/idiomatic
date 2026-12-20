//! Plain data types for decoded answer rows, skips, unknowns, and tabular projections.
use super::constants::DEFAULT_ROW_LIMIT;
use crate::domain::admit::types::FlagState;
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use instrumentation::PointName;
use ryo_language::author::types::FilePath;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::types::{ByteSpan, ColumnName, RowCount};
use ryo_tree::locate::types::Place;
use std::vec::IntoIter as VecIntoIter;

/// Ordered projection column headings for a single query.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct QueryColumnHeadings(pub Vec<ColumnName>);

impl Deref for QueryColumnHeadings {
    type Target = Vec<ColumnName>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for QueryColumnHeadings {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ColumnName>> for QueryColumnHeadings {
    fn from(value: Vec<ColumnName>) -> Self {
        Self(value)
    }
}

impl From<QueryColumnHeadings> for Vec<ColumnName> {
    fn from(value: QueryColumnHeadings) -> Self {
        value.0
    }
}

impl IntoIterator for QueryColumnHeadings {
    type Item = ColumnName;
    type IntoIter = VecIntoIter<ColumnName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a QueryColumnHeadings {
    type Item = &'a ColumnName;
    type IntoIter = SliceIter<'a, ColumnName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Decoded emitted rows returned by [`super::interface::DecodeTableServicePort::decode_answers`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedEmittedRows(pub Vec<EmittedRow>);

impl Deref for DecodedEmittedRows {
    type Target = Vec<EmittedRow>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for DecodedEmittedRows {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<EmittedRow>> for DecodedEmittedRows {
    fn from(value: Vec<EmittedRow>) -> Self {
        Self(value)
    }
}

impl From<DecodedEmittedRows> for Vec<EmittedRow> {
    fn from(value: DecodedEmittedRows) -> Self {
        value.0
    }
}

impl IntoIterator for DecodedEmittedRows {
    type Item = EmittedRow;
    type IntoIter = VecIntoIter<EmittedRow>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a DecodedEmittedRows {
    type Item = &'a EmittedRow;
    type IntoIter = SliceIter<'a, EmittedRow>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Decoded UTF-8 symbol or text value inside [`DecodedCell::Symbol`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CellSymbol(pub Box<str>);

impl From<String> for CellSymbol {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for CellSymbol {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Box::<str>::from(value))
    }
}

impl AsRef<str> for CellSymbol {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl Display for CellSymbol {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Decoded signed 64-bit integer value inside [`DecodedCell::Number`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CellNumber(pub i64);

impl From<i64> for CellNumber {
    #[inline]
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<CellNumber> for i64 {
    #[inline]
    fn from(value: CellNumber) -> Self {
        value.0
    }
}

impl Display for CellNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Diagnostic explanation carried by [`SkipReason::Other`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SkipDetail(pub Box<str>);

impl From<String> for SkipDetail {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for SkipDetail {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Box::<str>::from(value))
    }
}

impl AsRef<str> for SkipDetail {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl Display for SkipDetail {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Partial-read explanation carried by [`Unknown`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct UnknownExplanation(pub Box<str>);

impl From<String> for UnknownExplanation {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for UnknownExplanation {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Box::<str>::from(value))
    }
}

impl AsRef<str> for UnknownExplanation {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl Display for UnknownExplanation {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Whether a decoded syntax node's originating file path was resolved from the answer vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum NodeFile {
    /// Resolved repository-relative file path.
    Known(FilePath),
    /// File path was absent from the answer word table.
    Unknown,
}

/// Decoded syntax node identity with its resolved file path state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CellNode {
    /// Raw packed syntax node identity (`file_id << 32 | node_position`).
    pub id: NodeId,
    /// Resolved repository-relative file path when known.
    pub file: NodeFile,
}

/// One decoded non-null cell value inside an emitted row or tabular cell.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DecodedCell {
    /// Repository-relative file path.
    File(FilePath),
    /// Syntax node identity.
    Node(CellNode),
    /// Byte span in a source file.
    Span(ByteSpan),
    /// Decoded UTF-8 symbol or text value.
    Symbol(CellSymbol),
    /// Signed 64-bit integer.
    Number(CellNumber),
    /// Boolean flag state.
    Flag(FlagState),
}

impl Display for DecodedCell {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::File(path) => f.write_str(path.as_ref()),
            Self::Node(node) => write!(f, "{}", u64::from(node.id)),
            Self::Span(span) => write!(f, "{}..{}", u32::from(span.start), u32::from(span.end)),
            Self::Symbol(text) => f.write_str(text.as_ref()),
            Self::Number(number) => write!(f, "{number}"),
            Self::Flag(flag) => write!(f, "{flag}"),
        }
    }
}

/// Decoded value slot: either a present [`DecodedCell`] or absent (`Nothing`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Slot {
    /// Present typed cell value.
    Value(DecodedCell),
    /// Absent (null or unprojected) slot.
    #[default]
    Nothing,
}

/// Deduplication identity of an emitted row within its rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RowKey(pub Vec<Slot>);

/// One named column cell emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EmittedColumn {
    /// Projected column name.
    pub name: ColumnName,
    /// Decoded cell value or `Slot::Nothing`.
    pub value: Slot,
}

/// One decoded row emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EmittedRow {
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
pub(crate) enum SkipReason {
    /// Syntax recovery rejected the file under `AcceptedSyntax` applicability.
    SyntaxError,
    /// No linked language claimed the file.
    UnclaimedLanguage,
    /// Glob include/exclude selection omitted the file.
    ExcludedByGlob,
    /// Other diagnostic skip explanation.
    Other(SkipDetail),
}

/// Record of a rule skipped on a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Skipped {
    /// Rule identifier.
    pub rule: RuleId,
    /// Repository-relative file path.
    pub path: FilePath,
    /// Why the rule was skipped.
    pub reason: SkipReason,
}

/// Record of a file or repository scope a rule could not completely judge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unknown {
    /// Rule identifier.
    pub rule: RuleId,
    /// Repository-relative file path (or empty path for repository scope).
    pub path: FilePath,
    /// Partial-read explanation.
    pub explanation: UnknownExplanation,
}

/// Maximum number of rows retained in a tabular `rows` report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RowLimit(pub usize);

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
pub(crate) enum QueryPlurality {
    /// Exactly one query (refusals omit rule prefix and table omits leading `rule` column).
    One,
    /// Two or more queries (refusals prefix the rule identifier and table prefixes `rule` column).
    Several,
}

/// One row of a finished tabular `rows` projection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TabularRow {
    /// Ordered cell slots matching the report's columns.
    pub cells: Vec<Slot>,
}

/// Finished tabular projection produced from decoded emitted rows and checked headings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProjectedRows {
    /// Ordered column headings (`[rule,] <unioned headings...>, line, column`).
    pub columns: Vec<ColumnName>,
    /// Retained rows capped at `limit`.
    pub rows: Vec<TabularRow>,
    /// Total rows emitted before truncation.
    pub total: RowCount,
    /// Rows retained after applying `limit`.
    pub shown: RowCount,
}

/// Result of decoding one `RuleAnswer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedAnswer {
    /// Decoded emitted rows.
    pub rows: Vec<EmittedRow>,
    /// Skipped rule/file entries.
    pub skipped: Vec<Skipped>,
    /// Partial-evidence unknowns.
    pub unknowns: Vec<Unknown>,
}

/// Closed vocabulary for decode measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecodePoint {
    /// Decode file and closed answers for one slot.
    Decode,
    /// Project the emitted rows onto their union of headings.
    Project,
}

impl From<DecodePoint> for PointName {
    fn from(value: DecodePoint) -> Self {
        match value {
            DecodePoint::Decode => {
                const { instrumentation::point_literal(super::constants::POINT_DECODE_SLOT_ANSWERS) }
            }
            DecodePoint::Project => {
                const { instrumentation::point_literal(super::constants::POINT_PROJECT_ROWS) }
            }
        }
    }
}
