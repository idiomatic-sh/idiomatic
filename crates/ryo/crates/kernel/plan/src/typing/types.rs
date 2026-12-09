//! Typing types: argument fault taxonomy, located fault wrapper, typing state, and typed query output.

use crate::typing::errors::TypingError;
use ryo_operators::{StepCount, StepScope};
use ryo_relations::{RelationName, Vocabulary, WordBlock};
use ryo_ryoql::{Attribution, CheckedQuery, ParameterType, QuerySpan, StepName};
use ryo_table::{CellKind, ColumnName, NameText};
use std::collections::HashMap;
/// Why an operator argument cannot be used, displayed inside [`TypingError::BadArgument`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArgumentFault {
    /// Graph root, source, and destination columns differ in kind.
    MatchingGraphEntities,
    /// Graph root and edge partition key kinds differ.
    MatchingGraphKeys,
    /// Graph edge order column is not numeric.
    NumericGraphOrder,
    /// Worklist state/before/after/lower/upper kinds differ.
    MatchingStates,
    /// Required argument is missing.
    Missing,
    /// Expected a single name.
    ExpectedName,
    /// Expected a list of names.
    ExpectedNames,
    /// Expected a relation or step input.
    ExpectedInput,
    /// Expected a map argument.
    ExpectedMap,
    /// Expected a `[side, column]` pair.
    ExpectedSideAndColumn,
    /// Expected `left` or `right`.
    ExpectedSide,
    /// Right input columns do not match left input columns.
    SameColumns,
    /// Left and right key lists differ in length or are empty.
    MatchingKeys,
    /// Invalid axis direction keyword.
    ExpectedDirection,
    /// Invalid `as-of` bound keyword.
    ExpectedBound,
    /// Invalid `rows` `from` argument.
    ExpectedRows,
    /// Sibling axis over a relation other than native child edges.
    SiblingOverTree,
    /// Undeclared parameter.
    Undeclared,
    /// Invalid `extend` value kind (numbers and parameters only).
    NumbersAndParametersOnly,
    /// Expected a text-typed column.
    ExpectedTextColumn,
    /// Expected a tables parameter.
    ExpectedTables,
    /// Expected a text-sets parameter.
    ExpectedTextSets,
    /// Operation does not exist.
    NoSuchOperation,
    /// `select` cannot be called as an operator.
    NotACall,
}

/// A [`TypingError`] paired with its optional source attribution for `CheckError` conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocatedFault {
    /// Innermost attribution (fragment or root origin).
    pub origin: Attribution,
    /// Underlying typing fault.
    pub error: TypingError,
}

/// Successful output of typing a [`ryo_ryoql::CheckedQuery`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TypedQuery {
    /// Historical typed step count (including hosted declarations and unreferenced steps).
    pub steps: StepCount,
    /// Output column names of the emitted step in order.
    pub headings: Vec<ColumnName>,
}

/// Whether a source step represents native syntax-child edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeEdges {
    /// Source comes directly from native child edges (`syntax-child`).
    Native,
    /// Any other relation or transformed step.
    Other,
}

/// Whether a named capture group exists in a parsed regular expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CapturePresence {
    /// The capture group is defined.
    Found,
    /// No capture group with that name exists.
    Missing,
}

/// Whether an operand matches a requested kind category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperandMatch {
    /// Operand belongs to the checked kind category.
    Matches,
    /// Operand belongs to another kind category.
    Differs,
}

/// Whether two kinds or operands are compatible under a comparison or join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KindCompat {
    /// Operands or columns are compatible.
    Compatible,
    /// Operands or columns are incompatible.
    Incompatible,
}

/// Whether a schema contains at least one matching column kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnPresence {
    /// At least one matching column is present.
    Present,
    /// No matching column is present.
    Absent,
}

/// Whether a call supplies a named argument slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArgPresence {
    /// Argument is present on the call.
    Present,
    /// Argument is absent on the call.
    Absent,
}

/// Error constructor selector for unique-argument validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UniqueArgError {
    /// Extra or repeated argument on `render-syntax` or `fits-rendered`.
    Semantic,
    /// Extra or repeated argument on `span-between`.
    Span,
    /// Extra or repeated argument on `span-bounds`.
    SpanBounds,
    /// Extra or repeated argument on `source-matches`.
    SourceMatches,
}

/// Position of a join side column within the combined field vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FieldIndex(pub usize);

/// Running count of typed steps (hosted declarations plus statements).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TypedStepCount(pub usize);

/// Named call argument slot spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotName(pub &'static str);

/// Borrowed join side alias spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JoinSideAlias<'a>(pub &'a str);

/// Borrowed column name key for lookups and checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnKey<'a>(pub &'a str);

/// Borrowed relation name key for resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RelationLookupKey<'a>(pub &'a str);

/// Borrowed operator name spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpName<'a>(pub &'a str);

/// Borrowed relation signature cell type word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TypeWord<'a>(pub &'a str);

/// Indefinite article (`a` or `an`) for refusal wording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Article(pub &'static str);

/// Owned word or column spelling extracted from a call argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgWord(pub String);

/// Borrowed named capture group target for regex HIR inspection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CaptureGroup<'a>(pub &'a str);

/// One typed column tracked during `judge`.
#[derive(Clone, Debug)]
pub(crate) struct TypedColumn {
    /// Column name.
    pub name: ColumnName,
    /// Storage cell kind.
    pub kind: CellKind,
    /// Closed vocabulary metadata (for `UnknownWord` checks).
    pub words: Vocabulary,
}

/// Typed output of a single lowered statement or source.
#[derive(Clone, Debug)]
pub(crate) struct TypedStep {
    /// Optional local step name and identity.
    pub name: Option<StepName>,
    /// Output columns in order.
    pub fields: Vec<TypedColumn>,
    /// Whether the step is per-file or cross-file.
    pub scope: StepScope,
    /// Whether this source is a native syntax-child edge relation (for `SiblingOverTree`).
    pub native_edges: NativeEdges,
}

/// Resolved operand type in a filter or scalar expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperandKind {
    /// Column of a step with its cell kind.
    Column(CellKind),
    /// Declared parameter with its parameter type.
    Parameter(ParameterType),
    /// Literal or computed text.
    Text,
    /// Literal integer.
    Number,
}

/// One addressable join side column entry.
pub(crate) struct SideColumn<'a> {
    /// Side alias.
    pub alias: JoinSideAlias<'a>,
    /// Column name.
    pub column: ColumnKey<'a>,
    /// Position in combined fields.
    pub index: FieldIndex,
}

/// Pre-resolved closed vocabulary words and owner name for one [`WordBlock`].
#[derive(Clone, Debug)]
pub(crate) struct ClosedWordSet {
    /// Human-readable owner of the closed vocabulary.
    pub owner: NameText<'static>,
    /// Allowed word spellings for this block.
    pub words: Vec<NameText<'static>>,
}

/// Mutable state for typing one [`CheckedQuery`].
pub(crate) struct TypingState<'a> {
    /// Checked query being typed.
    pub query: &'a CheckedQuery,
    /// Pre-resolved catalog relations referenced by `query`.
    pub catalog_steps: HashMap<RelationName, TypedStep>,
    /// Pre-resolved closed vocabulary sets referenced by `catalog_steps`.
    pub closed_words: HashMap<WordBlock, ClosedWordSet>,
    /// Typed steps pushed so far (hosted declarations first, then query steps).
    pub steps: Vec<TypedStep>,
    /// Historical typed step counter (hosted + statements).
    pub step_count: TypedStepCount,
    /// Current statement span.
    pub span: QuerySpan,
}
