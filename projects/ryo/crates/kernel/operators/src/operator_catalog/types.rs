//! Typed operator calls and their spelling in a query.
use crate::compare::types::{LiteralText, PlanConstant, WholeNumber};
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operands::types::{
    AsOfBound, CaptureSeparator, CapturedText, ConstantRow, CountMark, CountedRows, Direction,
    EdgeKeys, ExistsMark, ExtendedValue, OptionalColumn, OrderComparison, OutputColumn, ProbeMark,
    RowCondition, SelectSource, SelectedColumns, StepInputs,
};
use crate::steps::types::{RelationInput, StepNumber};
use ryo_table::table::types::ColumnName;
use std::sync::Arc;

/// Stable identity of a source operator or internal base relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OperatorName {
    /// Query spelling lowered to a select.
    Join,
    /// `antijoin`.
    Antijoin,
    /// `as-of`.
    AsOf,
    /// `axis`.
    Axis,
    /// `base`.
    Base,
    /// `capture`.
    Capture,
    /// `closure`.
    Closure,
    /// `cycles`.
    Cycles,
    /// `difference`.
    Difference,
    /// `extend`.
    Extend,
    /// `fits-rendered`.
    FitsRendered,
    /// `follow`.
    Follow,
    /// `group-count`.
    GroupCount,
    /// `group-digest`.
    GroupDigest,
    /// `group-max`.
    GroupMax,
    /// `group-min`.
    GroupMin,
    /// `group-ordinal`.
    GroupOrdinal,
    /// `intersection`.
    Intersection,
    /// `order`.
    Order,
    /// `ordered-dfs`.
    OrderedDfs,
    /// `ordered-match`.
    OrderedMatch,
    /// `prefixes`.
    Prefixes,
    /// `project`.
    Project,
    /// `rank`.
    Rank,
    /// `render-syntax`.
    RenderSyntax,
    /// `replace`.
    Replace,
    /// `rows`.
    Rows,
    /// `select`.
    Select,
    /// `source-matches`.
    SourceMatches,
    /// `span-between`.
    SpanBetween,
    /// `span-bounds`.
    SpanBounds,
    /// `subtree-class`.
    SubtreeClass,
    /// `union`.
    Union,
    /// `words`.
    Words,
    /// `worklist`.
    Worklist,
}

/// Result of looking up a query word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorLookup {
    /// The recognized operator.
    Named(OperatorName),
    /// The catalog does not recognize the spelling.
    Unknown,
}

collection!(call_types);

/// Borrowed query word for catalog lookup.
#[derive(Debug, PartialEq, Eq)]
pub struct OperatorWord<'a>(&'a str);
impl<'a> From<&'a str> for OperatorWord<'a> {
    fn from(word: &'a str) -> Self {
        Self(word)
    }
}
impl<'a> From<OperatorWord<'a>> for &'a str {
    fn from(word: OperatorWord<'a>) -> Self {
        word.0
    }
}

/// `antijoin`: the rows of the left input whose key no row of the right input has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AntijoinArguments {
    /// The rows kept.
    pub left: StepNumber,
    /// The rows that remove them.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ColumnName>,
    /// The right key's columns, in the same order.
    pub right_on: Vec<ColumnName>,
}

/// `as-of`: each left row with the nearest right row of its key on the order the bound names.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AsOfArguments {
    /// The rows each answered once.
    pub left: StepNumber,
    /// The rows searched.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ColumnName>,
    /// The right key's columns.
    pub right_on: Vec<ColumnName>,
    /// The left order column.
    pub left_order: ColumnName,
    /// The right order column.
    pub right_order: ColumnName,
    /// Which right row is the nearest.
    pub bound: AsOfBound,
    /// The columns written, each from one side.
    pub output: Vec<OutputColumn>,
}

/// `axis`: each start with the relatives the tree relation's direction reaches, kept to those of the
/// domain.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub struct AxisArguments {
    /// The starts.
    pub from: StepNumber,
    /// The tree relation walked.
    pub relation: StepNumber,
    /// Which way.
    pub direction: Direction,
    /// The relatives admitted.
    pub domain: StepNumber,
    /// Whether an existence check suffices for this traversal.
    pub exists: ExistsMark,
}

/// `capture`: every input row whose text column a pattern matches, with its named captures as columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CaptureArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text column matched.
    pub path: ColumnName,
    /// The pattern, with its captures.
    pub pattern: LiteralText,
    /// The captures kept as columns.
    pub captures: Vec<ColumnName>,
    /// `separator`: the characters a `{name}` slot may not hold (a `{*name}` slot may); none given: any.
    pub separator: CaptureSeparator,
}

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EdgeArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ColumnName,
    /// The column containing each edge destination.
    pub destination: ColumnName,
    /// The ordered columns identifying independent graphs.
    pub keys: EdgeKeys,
}

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CyclesArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ColumnName,
    /// The column containing each edge destination.
    pub destination: ColumnName,
}

/// Inputs and operand ordering for set difference or intersection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SetArguments {
    /// Step furnishing the left operand.
    pub left: StepNumber,
    /// Step furnishing the right operand.
    pub right: StepNumber,
    /// Steps in the order written by the caller.
    pub written_inputs: StepInputs,
}

/// `extend`: every input row with constant columns added.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtendArguments {
    /// The rows extended.
    pub from: StepNumber,
    /// The columns added, in the order the query wrote them.
    pub values: Vec<ExtendedValue>,
}

/// `fits-rendered`: the rows whose texts, rendered with literals between them, fit on one line.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FitsRenderedArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text columns rendered.
    pub texts: Vec<ColumnName>,
    /// The literals between them.
    pub literals: Vec<LiteralText>,
    /// The span whose line is measured.
    pub span: ColumnName,
    /// The longest line.
    pub max_line: WholeNumber,
    /// The width of a tab.
    pub tab_width: WholeNumber,
}

/// `group-count`: one row per key, with how many rows (or distinct values of a column) it has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupCountArguments {
    /// The rows counted.
    pub from: StepNumber,
    /// The key columns.
    pub keys: Vec<ColumnName>,
    /// The column the count is written to.
    pub count: ColumnName,
    /// What is counted.
    pub distinct: CountedRows,
}

/// Partition keys and result names for distinct-value digests.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupDigestArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Columns identifying each partition, in written order.
    pub keys: Vec<ColumnName>,
    /// Column containing the values to count and digest once.
    pub distinct: ColumnName,
    /// Name of the output digest column.
    pub digest: ColumnName,
    /// Name of the output count column.
    pub count: ColumnName,
}

/// `group-min` and `group-max`: one row per key, the one with the least (or the greatest) order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupOrderArguments {
    /// The rows.
    pub from: StepNumber,
    /// The key columns.
    pub keys: Vec<ColumnName>,
    /// The order column.
    pub order: ColumnName,
}

/// `group-ordinal`: every row with its place among the rows of its key, in the order column's order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupOrdinalArguments {
    /// The rows.
    pub from: StepNumber,
    /// The key columns.
    pub keys: Vec<ColumnName>,
    /// The order column.
    pub order: ColumnName,
    /// The column the place is written to.
    pub output: ColumnName,
}

/// Partitioning, comparison order and the output ordinal columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Columns identifying each partition, in written order.
    pub keys: Vec<ColumnName>,
    /// Comparison keys in decreasing priority.
    pub by: Vec<OrderComparison>,
    /// Name of the output position column.
    pub position: ColumnName,
    /// Name of the output rank column.
    pub rank: ColumnName,
    /// Name of the output distance between successive ranks.
    pub step: ColumnName,
}

/// `ordered-dfs`: a depth-first walk of an edge relation from each root, in the order column's order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderedDfsArguments {
    /// The roots.
    pub from: StepNumber,
    /// The root column.
    pub root: ColumnName,
    /// The edges.
    pub edges: StepNumber,
    /// The source column.
    pub source: ColumnName,
    /// The destination column.
    pub destination: ColumnName,
    /// The order column.
    pub order: ColumnName,
    /// The edge column.
    pub edge: ColumnName,
    /// The key columns.
    pub keys: Vec<ColumnName>,
    /// The column the visit's place is written to.
    pub output: ColumnName,
}

/// `ordered-match`: left and right rows of one key paired in the order of their order columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderedMatchArguments {
    /// The left rows.
    pub left: StepNumber,
    /// The right rows.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ColumnName>,
    /// The right key's columns.
    pub right_on: Vec<ColumnName>,
    /// The left order column.
    pub left_order: ColumnName,
    /// The right order column.
    pub right_order: ColumnName,
    /// The columns written, each from one side.
    pub output: Vec<OutputColumn>,
}

/// `prefixes`: each input row once for every dotted prefix of a text column: the text itself and each
/// part of it that ends before a separator.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PrefixesArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text column.
    pub text: ColumnName,
    /// The separator.
    pub separator: LiteralText,
    /// The column each prefix is written to.
    pub output: ColumnName,
}

/// `project`: the distinct rows of some columns of the input.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectArguments {
    /// The rows.
    pub from: StepNumber,
    /// The columns kept.
    pub columns: Vec<ColumnName>,
}

/// Input ranking sets and the output rank column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RankArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Column to read on this input.
    pub column: ColumnName,
    /// Groups of values in rank order.
    pub sets: PlanConstant,
    /// Name of the resulting column.
    pub output: ColumnName,
}

/// `render-syntax`: every input row with the source text of a node rendered for a context.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenderSyntaxArguments {
    /// The rows.
    pub from: StepNumber,
    /// The node column.
    pub node: ColumnName,
    /// The context it is rendered for.
    pub context: LiteralText,
    /// The column the text is written to.
    pub output: ColumnName,
}

/// `replace`: every input row with a text column's matches of a pattern replaced.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReplaceArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text column.
    pub text: ColumnName,
    /// The pattern.
    pub pattern: LiteralText,
    /// What each match is replaced with.
    pub replacement: LiteralText,
    /// The column the result is written to.
    pub output: ColumnName,
}

/// `rows`: a constant table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RowsArguments {
    /// The rows, each its cells in column order.
    pub rows: Vec<ConstantRow>,
    /// The columns.
    pub columns: Vec<ColumnName>,
}

/// Literal rows shared between plan records.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedRows(RowStorage);

/// Literal records shared between plans which read the same authored rows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RowStorage(pub Arc<RowsArguments>);

impl AsRef<RowStorage> for SharedRows {
    fn as_ref(&self) -> &RowStorage {
        &self.0
    }
}

impl From<RowsArguments> for SharedRows {
    fn from(value: RowsArguments) -> Self {
        Self(RowStorage(Arc::new(value)))
    }
}

/// `source-matches`: every match of a pattern in the source text of a row's span, with the columns the
/// query asks for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceMatchesArguments {
    /// The rows.
    pub from: StepNumber,
    /// The span searched.
    pub span: ColumnName,
    /// The column of the span's first line.
    pub base_line: OptionalColumn,
    /// The pattern.
    pub pattern: LiteralText,
    /// The column a match's span is written to.
    pub output: ColumnName,
    /// The column a match's line is written to.
    pub line_output: OptionalColumn,
    /// The capture group read.
    pub capture: OptionalColumn,
    /// The column the capture's span is written to.
    pub capture_output: OptionalColumn,
    /// The column the capture's text is written to.
    pub capture_text_output: OptionalColumn,
    /// The column the capture's line is written to.
    pub capture_line_output: OptionalColumn,
    /// `capture-texts`: further capture groups, each group's text written to its column ("" when the group
    /// took no part in the match), in the order written.
    pub capture_texts: Vec<CapturedText>,
}

/// `span-between`: every input row with the span from the start of one span to the end of another.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpanBetweenArguments {
    /// The rows.
    pub from: StepNumber,
    /// The span whose start begins it.
    pub start: ColumnName,
    /// The span whose end ends it.
    pub end: ColumnName,
    /// The column it is written to.
    pub output: ColumnName,
}

/// `span-bounds`: every input row with the start and the end of one of its spans.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpanBoundsArguments {
    /// The rows.
    pub from: StepNumber,
    /// The span column.
    pub span: ColumnName,
    /// The column its start is written to.
    pub start_output: ColumnName,
    /// The column its end is written to.
    pub end_output: ColumnName,
}

/// `subtree-class`: each root with the class of the subtree below it, two roots of one class exactly
/// when their subtrees are equal: the same label at every node (a leaf's label read from the leaves),
/// the same children, each reached by the same step of the edges.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SubtreeClassArguments {
    /// The roots.
    pub from: StepNumber,
    /// The tree's edges.
    pub relation: StepNumber,
    /// The nodes and their labels.
    pub labels: StepNumber,
    /// The leaves and their labels.
    pub leaves: StepNumber,
    /// The label columns of a node.
    pub label: Vec<ColumnName>,
    /// The label columns of a leaf.
    pub leaf_label: Vec<ColumnName>,
    /// The columns of an edge that tell its step from a node to a child.
    pub step: Vec<ColumnName>,
    /// The column the class is written to.
    pub output: ColumnName,
    /// The node column of the labels and the leaves.
    pub id: ColumnName,
    /// The parent column of an edge.
    pub parent: ColumnName,
    /// The child column of an edge.
    pub child: ColumnName,
}

/// `union`: the rows of two or more inputs, each once.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UnionArguments {
    /// The first input (determines output column order).
    pub left: StepNumber,
    /// The second input.
    pub right: StepNumber,
    /// Additional flattened inputs beyond the first two.
    pub extra: Vec<StepNumber>,
}

/// Input text and the output column for each word.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WordsArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Column containing the input spelling.
    pub text: ColumnName,
    /// Name of the output word column.
    pub word: ColumnName,
}

/// Roots, edges and lattice bounds of a worklist traversal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorklistArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Step supplying edge rows.
    pub edges: StepNumber,
    /// Step defining the ordering of states.
    pub lattice: StepNumber,
    /// Column identifying a root vertex.
    pub root: ColumnName,
    /// Column containing the initial state.
    pub state: ColumnName,
    /// Column identifying an edge origin.
    pub source: ColumnName,
    /// Column identifying an edge destination.
    pub destination: ColumnName,
    /// Column specifying transition order.
    pub order: ColumnName,
    /// Edge state before the transition.
    pub before: ColumnName,
    /// Name of the reached state in the emitted transition.
    pub output: ColumnName,
    /// Edge state after the transition.
    pub after: ColumnName,
    /// Lower endpoint of the lattice order.
    pub lower: ColumnName,
    /// Upper endpoint of the lattice order.
    pub upper: ColumnName,
    /// Root columns identifying the traversal partition.
    pub root_keys: Vec<ColumnName>,
    /// Corresponding partition columns on edges.
    pub edge_keys: Vec<ColumnName>,
    /// Steps in the order written by the caller.
    pub written_inputs: StepInputs,
}

/// Sources, projection and filters of one select.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SelectArguments {
    /// Named inputs in authored order.
    pub sources: Vec<SelectSource>,
    /// Columns retained in the result.
    pub columns: SelectedColumns,
    /// Condition a row must satisfy.
    pub condition: RowCondition,
    /// Indicates which side supplies existence probes.
    pub probe: ProbeMark,
    /// Whether to retain counts for a counted select.
    pub count: CountMark,
}

/// The selected recipe before assigning worker-specific literal IDs.
#[derive(Debug)]
pub enum SelectedRecipe {
    /// No literal table is required.
    Ready(PreparedStep),
    /// Resolve each cell in row order against this worker's dictionary.
    Rows(SharedRows),
}

/// The built-in set of typed operator factories has fixed dispatch.
/// Callers select a different vocabulary by supplying their own operator bindings.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct OperatorItems;
impl OperatorItems {
    /// Select all catalog operators for this owner.
    #[must_use]
    pub const fn all() -> Self {
        Self
    }
}
