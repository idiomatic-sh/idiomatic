//! Authored operands shared by the operator catalog and its individual row kernels.
use crate::compare::types::{
    LiteralText, PlanConstant, PlanExpression, SharedExpression, SourceAlias,
};
use crate::steps::types::{SourceOrdinal, StepNumber};
use ryo_table::table::types::ColumnName;
use std::sync::Arc;

/// Whether every `CellKind::File` cell in a per-file node is guaranteed to hold the open file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileDomain {
    /// Synthetic, hosted, or project-scoped inputs may carry foreign or absent file words.
    #[default]
    General,
    /// Strictly per-file tree/catalog inputs where every `File` cell equals the open file.
    SingleFileClean,
}

/// Producer steps traversed by an operation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StepInputs(pub Vec<StepNumber>);

/// Which side of a join a column comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    /// The left input.
    Left,
    /// The right input.
    Right,
}

/// A column an ordered step writes: its name, and the side and column it is read from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputColumn {
    /// The name it is written under.
    pub name: ColumnName,
    /// The input it is read from.
    pub side: Side,
    /// The column of that input.
    pub column: ColumnName,
}

/// Which right row an `as-of` answers: the nearest at or before the left row's order, before it, at or
/// after it, or after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AsOfBound {
    /// `at-or-before`.
    AtOrBefore,
    /// `before`.
    Before,
    /// `at-or-after`.
    AtOrAfter,
    /// `after`.
    After,
}

/// Separator specified for the captured slots.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CaptureSeparator {
    /// The query supplies no separator.
    Unwritten,
    /// The caller supplied this separator.
    Written(LiteralText),
}

/// A capture group of `source-matches`' `capture-texts` and the column its text is written to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CapturedText {
    /// The capture group's name in the pattern.
    pub group: ColumnName,
    /// The column its text is written to.
    pub output: ColumnName,
}

/// One row of a constant table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConstantRow {
    /// Its cells.
    pub cells: Vec<LiteralText>,
}

/// The planner's count mark on a select whose one reader counts its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CountMark {
    /// Made as rows.
    Unmarked,
    /// Never made: its reader is answered by counts.
    Counted,
}

/// What a `group-count` counts: every row, or the distinct values of one column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CountedRows {
    /// Every row: the query names no `distinct`.
    Every,
    /// The distinct values of this column.
    Distinct(ColumnName),
}

/// Which way an axis walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    /// To the parent.
    Parent,
    /// To the children.
    Child,
    /// To every ancestor.
    Ancestor,
    /// To every descendant.
    Descendant,
    /// To the nearest ancestor in the domain.
    NearestAncestor,
    /// To every descendant below the children of the starting entity: the children of the descendants.
    Deep,
    /// To the sibling just before the starting entity under its parent: the syntax tree's own order.
    PreviousSibling,
    /// To the sibling just after the starting entity under its parent: the syntax tree's own order.
    NextSibling,
}

/// The key columns of an edge walk: written, or not.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EdgeKeys {
    /// The query names none.
    Unwritten,
    /// The query names these.
    Written(Vec<ColumnName>),
}

/// The planner's existence mark on an axis: none, or a start keeps one row when it has an admitted
/// relative.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExistsMark {
    /// Every relative is a row.
    Unmarked,
    /// Its readers ask only whether a relative exists.
    Marked,
}

/// One constant column an `extend` adds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtendedValue {
    /// The column's name.
    pub name: ColumnName,
    /// Its value on every row.
    pub value: PlanConstant,
}

/// A name an operator may be given or not: a column, or a capture group.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OptionalColumn {
    /// The query names none.
    Unwritten,
    /// The query names this one.
    Written(ColumnName),
}

/// One lexicographic comparison in an ordered group.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderComparison {
    /// Column to read on this input.
    pub column: ColumnName,
    /// Comparison rule applied to this key.
    pub kind: OrderKind,
    /// Direction of this comparison.
    pub direction: SortDirection,
}

/// How an ordering key is interpreted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OrderKind {
    /// Compare numeric values.
    Number,
    /// Compare spelling bytes.
    Text,
    /// Compare numeric runs by value.
    Natural,
    /// Compare numeric runs and fold letter case.
    NaturalFolded,
}

/// A parameter's name, as the host supplies it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParameterName(String);
impl From<String> for ParameterName {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<ParameterName> for String {
    fn from(value: ParameterName) -> Self {
        value.0
    }
}
impl AsRef<str> for ParameterName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// The planner's semijoin mark on a two-source select: none, or the source probed (its place among the
/// sources).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProbeMark {
    /// Not a semijoin.
    Unmarked,
    /// This source is probed; the other is kept.
    Probed(SourceOrdinal),
    /// A necessary test from the sole consumer, using the original join order.
    Filtered(Box<PlanExpression>),
}

/// A select's tests: none, or one condition every kept row passes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowCondition {
    /// No test: every row of the sources is kept.
    Every,
    /// This condition.
    Tested(SharedExpression),
}

/// One item of a select: a column kept under a name, computed from the sources' columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SelectItem {
    /// The name it is kept under.
    pub name: ColumnName,
    /// What it holds.
    pub value: PlanExpression,
}

/// A source of a select: a step, under an alias or none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SelectSource {
    /// The step read.
    pub step: StepNumber,
    /// Its alias.
    pub alias: SourceAlias,
}

/// The columns a select keeps: every column of its sources (`*`), or the items it names.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SelectedColumns {
    /// `*`.
    All,
    /// These items, in order.
    Items(SharedItems),
}

/// Select expressions shared between plan records.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedItems(Arc<[SelectItem]>);

impl AsRef<[SelectItem]> for SharedItems {
    fn as_ref(&self) -> &[SelectItem] {
        &self.0
    }
}

impl From<Vec<SelectItem>> for SharedItems {
    fn from(items: Vec<SelectItem>) -> Self {
        Self(items.into())
    }
}

impl From<Arc<[SelectItem]>> for SharedItems {
    fn from(items: Arc<[SelectItem]>) -> Self {
        Self(items)
    }
}

/// Direction of an ordered comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SortDirection {
    /// Smallest key first.
    Ascending,
    /// Largest key first.
    Descending,
}

/// Whether `u64::MAX` (`NULL`) key words are discarded when extracting driving join keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NullKeyPolicy {
    /// Exclude `u64::MAX` (SQL/RyoQL equijoin `Select` semantics where null never equals null).
    SkipNull,
    /// Retain `u64::MAX` (`Antijoin` key-equality semantics where null matches null).
    KeepNull,
}
