//! Typing types: argument fault taxonomy, located fault wrapper, typing state, and typed query output.

use crate::typing::errors::TypingError;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::types::StepCount;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::description::types::RelationName;
use ryo_relations::terms::types::WordBlock;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_ryoql::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::NameText;
use std::collections::HashMap;
/// Why an operator argument cannot be used, displayed inside [`TypingError::BadArgument`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentFault {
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
pub struct LocatedFault {
    /// Innermost attribution (fragment or root origin).
    pub origin: Attribution,
    /// Underlying typing fault.
    pub error: TypingError,
}

/// Successful output of typing a [`ryo_ryoql::check::types::CheckedQuery`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedQuery {
    /// Historical typed step count (including hosted declarations and unreferenced steps).
    pub steps: StepCount,
    /// Output column names of the emitted step in order.
    pub headings: Vec<ColumnName>,
}

/// Whether a source step represents native syntax-child edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeEdges {
    /// Source comes directly from native child edges (`syntax-child`).
    Native,
    /// Any other relation or transformed step.
    Other,
}

/// Whether a named capture group exists in a parsed regular expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturePresence {
    /// The capture group is defined.
    Found,
    /// No capture group with that name exists.
    Missing,
}

/// Whether an operand matches a requested kind category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperandMatch {
    /// Operand belongs to the checked kind category.
    Matches,
    /// Operand belongs to another kind category.
    Differs,
}

/// Whether two kinds or operands are compatible under a comparison or join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindCompat {
    /// Operands or columns are compatible.
    Compatible,
    /// Operands or columns are incompatible.
    Incompatible,
}

/// Whether a schema contains at least one matching column kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnPresence {
    /// At least one matching column is present.
    Present,
    /// No matching column is present.
    Absent,
}

/// Whether a call supplies a named argument slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgPresence {
    /// Argument is present on the call.
    Present,
    /// Argument is absent on the call.
    Absent,
}

/// Error constructor selector for unique-argument validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniqueArgError {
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
pub struct FieldIndex(pub usize);

/// Named call argument slot spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotName(pub &'static str);

/// Borrowed join side alias spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinSideAlias<'a>(pub &'a str);

/// Borrowed column name key for lookups and checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnKey<'a>(pub &'a str);

/// Borrowed relation name key for resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationLookupKey<'a>(pub &'a str);

/// Borrowed operator name spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpName<'a>(pub &'a str);

/// Borrowed relation signature cell type word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeWord<'a>(pub &'a str);

/// Indefinite article (`a` or `an`) for refusal wording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Article(pub &'static str);

/// Owned word or column spelling extracted from a call argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgWord(pub String);

/// Borrowed named capture group target for regex HIR inspection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureGroup<'a>(pub &'a str);

/// Typed output of a single lowered statement or source.
#[derive(Clone, Debug)]
pub struct TypedStep {
    /// Optional local step name and identity.
    pub name: StepLabel,
    /// Output columns in order.
    pub fields: Vec<ColumnDescription>,
    /// Whether the step is per-file or cross-file.
    pub scope: StepScope,
    /// Whether this source is a native syntax-child edge relation (for `SiblingOverTree`).
    pub native_edges: NativeEdges,
}

/// Resolved operand type in a filter or scalar expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperandKind {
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
#[derive(Debug)]
pub struct SideColumn<'a> {
    /// Side alias.
    pub alias: JoinSideAlias<'a>,
    /// Column name.
    pub column: ColumnKey<'a>,
    /// Position in combined fields.
    pub index: FieldIndex,
}

/// Pre-resolved closed vocabulary words and owner name for one [`WordBlock`].
#[derive(Clone, Debug)]
pub struct ClosedWordSet {
    /// Human-readable owner of the closed vocabulary.
    pub owner: NameText<'static>,
    /// Allowed word spellings for this block.
    pub words: Vec<NameText<'static>>,
}

/// Completed work and source attribution when a statement session refuses a query.
#[derive(Debug, PartialEq, Eq)]
pub struct TypingRefusal {
    /// Hosted declarations and statements successfully typed before the fault.
    pub steps: StepCount,
    /// First failure with its source attribution.
    pub fault: Box<LocatedFault>,
}

/// A checked query with its catalog, vocabulary and hosted declarations resolved.
#[derive(Debug)]
pub struct PreparedTyping<'a> {
    /// Checked query supplied to the typing service.
    pub(crate) query: &'a CheckedQuery,
    /// `CatalogServicePort` relations referenced by the query.
    pub(crate) catalog_steps: HashMap<RelationName, TypedStep>,
    /// Closed vocabulary sets referenced by the resolved relations.
    pub(crate) closed_words: HashMap<WordBlock, ClosedWordSet>,
    /// Typed hosted declarations in input order.
    pub(crate) hosted: Vec<TypedStep>,
}

/// Mutable state for typing one [`CheckedQuery`].
#[derive(Debug)]
pub struct TypingState<'a> {
    /// Checked query being typed.
    pub(crate) query: &'a CheckedQuery,
    /// Pre-resolved catalog relations referenced by `query`.
    pub(crate) catalog_steps: HashMap<RelationName, TypedStep>,
    /// Pre-resolved closed vocabulary sets referenced by `catalog_steps`.
    pub(crate) closed_words: HashMap<WordBlock, ClosedWordSet>,
    /// Typed steps pushed so far (hosted declarations first, then query steps).
    pub(crate) steps: Vec<TypedStep>,
    /// Current statement span.
    pub(crate) span: QuerySpan,
}

/// A query statement has a name, while a relation input is addressed by its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepLabel {
    /// The source has no statement binding.
    Input,
    /// An explicit statement binding.
    Named(StepName),
}
/// Policies shared by the operator-specific typing workers.
#[derive(Debug)]
pub(crate) struct CallInputs<C, R> {
    /// Validate arguments and column constraints.
    pub(crate) checks: C,
    /// Resolve references to prior statements.
    pub(crate) resolve: R,
}

/// Ordered list of extracted argument words.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArgWords(pub Vec<ArgWord>);

impl core::ops::Deref for ArgWords {
    type Target = Vec<ArgWord>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ArgWords {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ArgWord>> for ArgWords {
    fn from(value: Vec<ArgWord>) -> Self {
        Self(value)
    }
}

impl From<ArgWords> for Vec<ArgWord> {
    fn from(value: ArgWords) -> Self {
        value.0
    }
}

impl AsRef<[ArgWord]> for ArgWords {
    fn as_ref(&self) -> &[ArgWord] {
        &self.0
    }
}

impl PartialEq<Vec<ArgWord>> for ArgWords {
    fn eq(&self, other: &Vec<ArgWord>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[ArgWord; N]> for ArgWords {
    fn eq(&self, other: &[ArgWord; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ArgWords {
    type Item = ArgWord;
    type IntoIter = std::vec::IntoIter<ArgWord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ArgWords {
    type Item = &'a ArgWord;
    type IntoIter = std::slice::Iter<'a, ArgWord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ArgWords {
    type Item = &'a mut ArgWord;
    type IntoIter = std::slice::IterMut<'a, ArgWord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<ArgWord> for ArgWords {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ArgWord>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<ArgWord> for ArgWords {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = ArgWord>,
    {
        self.0.extend(iter);
    }
}
