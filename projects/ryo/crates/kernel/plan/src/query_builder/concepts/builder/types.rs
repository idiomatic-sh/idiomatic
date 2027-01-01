//! Passive internal working state, indexes, and iterative worklist frames for typed query lowering.

use super::super::super::schema::{CompareBindingSpec, ComparePredSpec, CompareValueExpr};
use super::super::super::schema::{ContextEdge, LineAnchor, LineEdge, QueryEdgeKeySpec, Shape};
use super::super::super::types::FactSeries;
use super::super::super::types::OrderComparison;
use super::super::super::types::WrapperBranch;
use super::super::super::types::{FactExpr, LexicalTest, NodeTest};
use crate::compare_plan::concepts::compare_lowerer::types::PatternValidationCache;
use crate::compare_plan::types::{
    CompareCellType, CompareDistinct, CompareExpr, ExtractClause, ExtractExpr, RelationSchema,
};
use crate::pattern_plan::types::{
    CaptureMode, EdgePath, MatchClause, MatchElement, MatchValue, Navigation, Seal, Series,
    StructuralMatch,
};
use regex_syntax::hir::Hir;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{
    FieldCode, KindBits, ProviderCapabilities, SyntaxProperty, WordText,
};
use ryo_relations::table::types::Count;

/// Compile-pass deduplication state shared across all arms and rules in one build call.
pub(super) struct BuilderValidationCache<'a> {
    /// Directive regexes already proven valid via HIR all-branches action-group verification.
    pub(super) verified_directives: FxHashSet<BuilderTextSlice<'a>>,
    /// Extract-column byte regexes already proven valid via `regex::bytes::Regex::new`.
    pub(super) verified_extract_regexes: FxHashSet<WordText>,
    /// Stage-1/Stage-2 regex and glob cache passed through to `CompareLowererServicePort`.
    pub(super) pattern_cache: PatternValidationCache,
}

/// Nominal borrowed UTF-8 slice wrapper used for map/set keys and vocabulary lookups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct BuilderTextSlice<'a>(pub(super) &'a str);

/// Pre-indexed hash tables over a `KindVocabulary` enabling O(1) kind, field, and operator lookup.
pub(super) struct VocabIndex<'a> {
    /// Map from syntax kind spelling to dense vocabulary ordinal.
    pub(super) kinds: FxHashMap<BuilderTextSlice<'a>, Count>,
    /// Map from grammar field spelling to closed `FieldCode`.
    pub(super) fields: FxHashMap<BuilderTextSlice<'a>, FieldCode>,
    /// Set of valid fixed operator spellings.
    pub(super) fixed_set: FxHashSet<BuilderTextSlice<'a>>,
    /// Non-node vocabulary ordinals (`>= node_count`) declared as CST extras in `vocabulary.grammar`.
    pub(super) extra_elements: FxHashSet<Count>,
    /// Total count of syntax kinds in `vocabulary`.
    pub(super) total_kinds: Count,
    /// Number of AST node kinds preceding token kinds.
    pub(super) node_count: Count,
}

/// Auto-resolved element class and sorted concrete kind codes produced from a `KindSelection`.
pub(super) struct ResolvedKindSelection {
    /// Inferred element category (`Node`, `Token`, or `Element`).
    pub(super) element: MatchElement,
    /// Ascending-sorted deduplicated kind codes (empty for `KindSelection::Any`).
    pub(super) kinds: Vec<KindBits>,
}

/// Optional exported capture slot tracked bottom-up on each `BuilderShapeFrame`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportedSlot {
    /// No exported (`Project` or `Operand`) slot in this subtree.
    None,
    /// First exported slot captured in this subtree.
    Slot(Count),
}

/// Result of binding an anchor capture into `SlotTable`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct BoundCapture {
    /// Physical `CaptureMode` assigned to the anchor.
    pub(super) mode: CaptureMode,
    /// Exported slot for O(1) scoped-edge checks.
    pub(super) exported: ExportedSlot,
}

/// Root capture status of an extraction clause.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RootCapture<'a> {
    /// Root anchor is anonymous.
    Anonymous,
    /// Root anchor is bound to a named capture slice.
    Named(BuilderTextSlice<'a>),
}

/// Whether a correlated edge scopes its inner bindings away from outer/later siblings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopedMode {
    /// Bindings stay visible outside this edge.
    Unscoped,
    /// Bindings are popped when this edge closes (`Absent`, `Count`, `MoreThan`).
    Scoped,
}

/// Lowered quantifier seal paired with its binding scoping mode.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct LoweredSeal {
    /// Canonical `Seal`.
    pub(super) seal: Seal,
    /// Scoping behavior for captures inside the edge target.
    pub(super) scoped: ScopedMode,
}

/// Whether an anchor belongs to the root level or an edge target.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AnchorRole {
    /// Clause root anchor (wildcard `Node`/`Element` forbidden).
    Root,
    /// Nested edge target anchor.
    Nested,
}

/// Coarse evaluation cost tier enforcing cheapest-first inline test ordering.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TestCostTier {
    /// Cheapest: entry tags and operator spellings.
    TagAndOp = 0,
    /// Cheap: exact line numbers and line-head indentation checks.
    Coordinate = 1,
    /// Moderate: exact byte equality, prefix/suffix, and constant sets.
    LiteralBytes = 2,
    /// Inline correlated joins.
    InlineJoin = 3,
    /// Expensive: lazy syntax-property reads.
    SyntaxFact = 4,
    /// Most expensive: lexical regex search/exclude/capture.
    Regex = 5,
}

/// Resolved metadata for a pending context edge while lowering its target shape.
pub(super) struct BuilderPendingEdge<'a> {
    /// Bound navigation axis.
    pub(super) navigation: Navigation,
    /// Bound wrapper or barrier path.
    pub(super) through: EdgePath,
    /// Bound quantifier seal.
    pub(super) seal: Seal,
    /// Explicit or automatic sibling key specification.
    pub(super) key: &'a QueryEdgeKeySpec,
    /// Scoping behavior for bindings inside `target`.
    pub(super) scoped: ScopedMode,
    /// Watermark in `SlotTable::visible_undo` before entering `target`.
    pub(super) visible_mark: Count,
}

/// Resolved metadata for a pending line-neighbor edge while lowering its target line.
pub(super) struct PendingLineEdge {
    /// Bound `Prev` or `Next` navigation.
    pub(super) navigation: Navigation,
    /// Bound quantifier seal.
    pub(super) seal: Seal,
    /// Scoping behavior for bindings inside `target`.
    pub(super) scoped: ScopedMode,
    /// Watermark in `SlotTable::visible_undo` before entering `target`.
    pub(super) visible_mark: Count,
}

/// Pending edge payload stored on an iterative `BuilderShapeFrame`.
pub(super) enum PendingChild<'a> {
    /// No edge currently descending.
    Idle,
    /// Descending into a `ContextEdge`.
    Context(BuilderPendingEdge<'a>),
    /// Descending into a `LineEdge`.
    Line(PendingLineEdge),
}

/// Borrowed slice of outgoing edges on an iterative `BuilderShapeFrame`.
pub(super) enum FrameEdges<'a> {
    /// Context edges on `Node`, `Element`, `Token`, or `File`.
    Context(&'a [ContextEdge]),
    /// Neighbor line edges on `Line`.
    Line(&'a [LineEdge]),
}

/// One active stack frame during iterative `Shape -> StructuralMatch` lowering.
pub(super) struct BuilderShapeFrame<'a> {
    /// Partially built structural match node.
    pub(super) shape: StructuralMatch,
    /// Outgoing edges yet to be lowered.
    pub(super) edges: FrameEdges<'a>,
    /// Next edge index to visit.
    pub(super) next_edge: Count,
    /// Pending edge awaiting its lowered child.
    pub(super) pending: PendingChild<'a>,
    /// First exported (`Project` or `Operand`) slot captured anywhere in this subtree.
    pub(super) exported_slot: ExportedSlot,
}

/// Next step chosen by the iterative shape lowering loop.
pub(super) enum NextStep<'a> {
    /// Descend into a child `Shape`.
    DescendShape(&'a Shape),
    /// Descend into a child `LineAnchor`.
    DescendLine(&'a LineAnchor),
    /// Finish current frame and attach it to parent (or return root).
    FinishFrame,
}

/// Flat worklist item for pre-allocating inline `Join` and explicit `QueryEdgeKeySpec::By` captures.
pub(super) enum RefScanWork<'a> {
    /// Visit one `Shape`.
    Shape(&'a Shape),
    /// Visit one `LineAnchor`.
    Line(&'a LineAnchor),
    /// Scan a slice of `LexicalTest`s one element per iteration.
    LexTests(&'a [LexicalTest]),
    /// Scan a slice of `NodeTest`s one element per iteration.
    AutoTests(&'a [NodeTest]),
    /// Scan a slice of `ContextEdge`s one element per iteration.
    ContextEdges(&'a [ContextEdge]),
    /// Scan a slice of `WrapperBranch`s one element per iteration.
    WrapperBranches(&'a [WrapperBranch]),
    /// Scan a slice of `LineEdge`s one element per iteration.
    LineEdges(&'a [LineEdge]),
}

/// Dense logical-to-physical capture slot table for one Stage-1 clause.
pub(super) struct SlotTable<'a> {
    /// Dense slot names (`0` is projected).
    pub(super) names: Vec<WordText>,
    /// Number of outer (`emit`/`extent`/`where`/`or_groups`/`suppression`/`extract`) slots allocated before shape-ref preallocation.
    pub(super) outer_slot_count: Count,
    /// Active nesting depth of scoped edges (`Absent`, `Count`, `MoreThan`).
    pub(super) scoped_depth: Count,
    /// Map from logical capture name slice to dense slot index.
    pub(super) index_by_name: FxHashMap<BuilderTextSlice<'a>, Count>,
    /// Captures bound at least once in the lowered shape tree.
    pub(super) bound_set: FxHashSet<BuilderTextSlice<'a>>,
    /// Captures currently in scope mapped to their undo-log position for O(1) subtree-binding checks.
    pub(super) visible: FxHashMap<BuilderTextSlice<'a>, Count>,
    /// Undo log for popping scoped captures.
    pub(super) visible_undo: Vec<BuilderTextSlice<'a>>,
    /// Pre-indexed vocabulary lookup tables.
    pub(super) vocab_index: &'a VocabIndex<'a>,
}

/// Finalized Stage-1 `MatchClause` paired with its logical-to-dense capture slot map.
pub(super) struct LoweredMatchClause<'a> {
    /// Finalized and admitted canonical match clause.
    pub(super) clause: MatchClause,
    /// Map from logical capture name slice to physical slot index.
    pub(super) slot_map: FxHashMap<BuilderTextSlice<'a>, Count>,
}

/// Lowered Stage-1 `ExtractClause` paired with its derived `RelationSchema`.
pub(super) struct LoweredExtractPair {
    /// Lowered Stage-1 extraction clause.
    pub(super) clause: ExtractClause,
    /// Derived schema for the target relation.
    pub(super) schema: RelationSchema,
}

/// Unary `FactExpr` lowering frame deferred on the post-order worklist.
pub(super) enum LowerUnaryFactOp<'a> {
    /// `FactExpr::StripPrefix`.
    StripPrefix(BuilderTextSlice<'a>),
    /// `FactExpr::StripSuffix`.
    StripSuffix(BuilderTextSlice<'a>),
    /// `FactExpr::Lower`.
    Lower,
    /// `FactExpr::NaturalKey`.
    NaturalKey,
    /// `FactExpr::CharLen`.
    CharLen,
    /// `FactExpr::CountMatches`.
    CountMatches(BuilderTextSlice<'a>),
    /// `FactExpr::DistinctMatches`.
    DistinctMatches(BuilderTextSlice<'a>),
    /// `FactExpr::FirstInFile`.
    FirstInFile,
    /// `FactExpr::PrevInFile`.
    PrevInFile,
    /// `FactExpr::PriorCountInFile`.
    PriorCountInFile,
    /// `FactExpr::CountInFile`.
    CountInFile,
}

/// Binary `FactExpr` lowering frame deferred on the post-order worklist.
#[derive(Clone, Copy)]
pub(super) enum LowerBinaryFactOp {
    /// `FactExpr::Concat`.
    Concat,
    /// `FactExpr::Add`.
    Add,
    /// `FactExpr::Subtract`.
    Subtract,
}

/// Series-wrapper `FactExpr` lowering frame.
#[derive(Clone, Copy)]
pub(super) enum LowerSeriesWrapOp {
    /// `FactExpr::Maximum`.
    Maximum,
    /// `FactExpr::DistinctCount`.
    DistinctCount,
}

/// Binary `FactSeries` lowering frame.
#[derive(Clone, Copy)]
pub(super) enum LowerBinarySeriesOp {
    /// `FactSeries::Difference`.
    Difference,
    /// `FactSeries::PriorMax`.
    PriorMax,
}

/// Unified post-order worklist step for iterative `FactExpr` <-> `FactSeries` lowering.
pub(super) enum FactLowerWork<'a> {
    /// Visit one `FactExpr`.
    VisitExpr(&'a FactExpr),
    /// Visit one `FactSeries`.
    VisitSeries(&'a FactSeries),
    /// Wrap the top lowered `MatchValue` with a unary op.
    FinishUnary(LowerUnaryFactOp<'a>),
    /// Combine the top two lowered `MatchValue`s with a binary op.
    FinishBinary(LowerBinaryFactOp),
    /// Collect the top `Count` lowered `MatchValue`s into `MatchValue::Tuple`.
    FinishTuple(Count),
    /// Wrap the top lowered `Series` into `Maximum` or `DistinctCount`.
    FinishSeriesWrap(LowerSeriesWrapOp),
    /// Combine the top two lowered `Series` with a binary op.
    FinishBinarySeries(LowerBinarySeriesOp),
    /// Wrap the top lowered `MatchValue` into `Series::Value`.
    FinishSeriesValue,
}

/// Whether every element of a tuple has a text scalar domain (required for `TupleSet` membership).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TupleTextShape {
    /// Every element of the tuple is text-typed.
    AllText,
    /// At least one element of the tuple is non-text.
    Mixed,
}

/// Compile-time domain for Stage-1 `FactExpr` lowering separating sets from scalars.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FactDomain {
    /// Structural compatibility expression key (equality/inequality only).
    Expression,
    /// Borrowed or computed UTF-8 scalar text.
    Text,
    /// Signed 64-bit integer.
    Number,
    /// Fixed-arity tuple of scalar values (`arity >= 2`).
    Tuple {
        /// Number of elements in the tuple.
        arity: Count,
        /// Whether every element is scalar `Text` (eligible for `TupleSet` membership).
        text_shape: TupleTextShape,
    },
    /// Constant UTF-8 text set (legal only on RHS of `In`, `NotIn`, `Glob`, `NotGlob`).
    TextSet,
    /// Constant fixed-arity text-tuple set (legal only on RHS of `In`, `NotIn`).
    TupleSet(Count),
}

/// Closed domain for Stage-2 expression type checking separating sets from scalars.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CompareDomain {
    /// UTF-8 string or file path.
    TextLike,
    /// Signed 64-bit integer.
    Number,
    /// File-qualified byte span.
    Span,
    /// Stage-1 node/token witness identity.
    Witness,
    /// Fixed-arity tuple of scalar values.
    Tuple {
        /// Number of elements in the tuple.
        arity: Count,
        /// Whether every element is `TextLike` (eligible for `TupleSet` membership).
        text_shape: TupleTextShape,
    },
    /// Constant UTF-8 text set (legal only on RHS of `In`, `NotIn`, `Glob`, `NotGlob`).
    TextSet,
    /// Constant 64-bit integer set (legal only on RHS of `In`, `NotIn`).
    NumberSet,
    /// Constant fixed-arity text-tuple set (legal only on RHS of `In`, `NotIn`).
    TupleSet(Count),
}

/// Immutable pre-indexed relation schemas shared across all Stage-2 compare clauses in one `MultiQuerySpec`.
pub(super) struct CompareSchemaIndex<'a> {
    /// Pre-indexed schemas in slice order.
    pub(super) indexed_schemas: Vec<IndexedSchema<'a>>,
    /// Pre-indexed map from relation name slice to index into `indexed_schemas`.
    pub(super) schema_index_map: FxHashMap<BuilderTextSlice<'a>, Count>,
}

/// Pre-indexed column metadata inside one `IndexedSchema`.
#[derive(Clone, Copy)]
pub(super) struct IndexedColumn {
    /// Zero-based column ordinal.
    pub(super) index: Count,
    /// Closed cell domain.
    pub(super) cell_type: CompareCellType,
}

/// Pre-indexed relation schema enabling O(1) column lookup by name.
pub(super) struct IndexedSchema<'a> {
    /// O(1) column map keyed by column name slice.
    pub(super) columns_map: FxHashMap<BuilderTextSlice<'a>, IndexedColumn>,
}

/// Prior shadowed binding index for the same alias inside `CompareCtx`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PrevBindingSlot {
    /// No outer binding shared this alias.
    None,
    /// Outer binding index shadowed by this binding.
    Index(Count),
}

/// Bound Stage-2 relation alias paired with its pre-indexed schema index and shadowed chain link.
pub(super) struct BoundCompareTable<'a> {
    /// Binding alias slice.
    pub(super) alias: BuilderTextSlice<'a>,
    /// Index into `CompareSchemaIndex::indexed_schemas`.
    pub(super) schema_idx: Count,
    /// Previous binding index sharing `alias` (if shadowed by a subquery).
    pub(super) prev_alias_slot: PrevBindingSlot,
}

/// Per-clause Stage-2 lowering context borrowing shared pre-indexed schemas and owning active bindings.
pub(super) struct CompareCtx<'a, 's> {
    /// Immutable shared schema index built once per `MultiQuerySpec`.
    pub(super) schemas: &'s CompareSchemaIndex<'a>,
    /// Active outer + subquery bindings in declaration order.
    pub(super) bindings: Vec<BoundCompareTable<'a>>,
    /// Map from alias slice to the innermost active binding index.
    pub(super) alias_index_map: FxHashMap<BuilderTextSlice<'a>, Count>,
}

/// Unary Stage-2 `CompareValueExpr` lowering op without extra text.
#[derive(Clone, Copy)]
pub(super) enum LowerCmpUnaryOp {
    /// `CompareValueExpr::Lower`.
    Lower,
    /// `CompareValueExpr::CharLen`.
    CharLen,
    /// `CompareValueExpr::NaturalKey`.
    NaturalKey,
}

/// Unary Stage-2 `CompareValueExpr` lowering op with extra text slice.
#[derive(Clone, Copy)]
pub(super) enum LowerCmpUnaryTextOp<'a> {
    /// `CompareValueExpr::Capture`.
    Capture(BuilderTextSlice<'a>),
    /// `CompareValueExpr::StripPrefix`.
    StripPrefix(BuilderTextSlice<'a>),
    /// `CompareValueExpr::StripSuffix`.
    StripSuffix(BuilderTextSlice<'a>),
}

/// Binary Stage-2 `CompareValueExpr` lowering op.
#[derive(Clone, Copy)]
pub(super) enum LowerCmpBinaryOp {
    /// `CompareValueExpr::Concat`.
    Concat,
    /// `CompareValueExpr::Add`.
    Add,
    /// `CompareValueExpr::Subtract`.
    Subtract,
}

/// Post-order worklist step for iterative `CompareValueExpr` lowering.
pub(super) enum CmpExprLowerWork<'a> {
    /// Visit one `CompareValueExpr`.
    Visit(&'a CompareValueExpr),
    /// Combine the top `Count` lowered expressions into `CompareExpr::Tuple`.
    FinishTuple(Count),
    /// Wrap the top lowered expression with a unary op.
    FinishUnary(LowerCmpUnaryOp),
    /// Wrap the top lowered expression with a unary text op.
    FinishUnaryText(LowerCmpUnaryTextOp<'a>),
    /// Combine the top two lowered expressions with a binary op.
    FinishBinary(LowerCmpBinaryOp),
}

/// Post-order worklist step for iterative `ComparePredSpec` lowering.
pub(super) enum CmpPredLowerWork<'a> {
    /// Visit one `ComparePredSpec`.
    Visit(&'a ComparePredSpec),
    /// Combine the top two lowered predicates into `And`.
    FinishAnd,
    /// Combine the top two lowered predicates into `Or`.
    FinishOr,
    /// Pop the innermost binding and wrap the top lowered predicate in `NotExists`.
    FinishNotExists(BuilderTextSlice<'a>),
    /// Pop the innermost binding and wrap the top lowered predicate in `Exists`.
    FinishExists(BuilderTextSlice<'a>),
    /// Pop the innermost binding and wrap the top lowered predicate in `Count`.
    FinishCount {
        /// Relation name slice.
        relation: BuilderTextSlice<'a>,
        /// Resolved distinct column selector.
        distinct: CompareDistinct,
        /// Numeric comparison operator.
        comparison: OrderComparison,
        /// Lowered right-hand numeric expression.
        rhs: CompareExpr,
    },
    /// Push a subquery binding onto `CompareCtx` before visiting its predicate.
    PushSubqueryBinding(&'a CompareBindingSpec),
}

/// Lowered Stage-1 `MatchValue` paired with its O(1)-propagated `FactDomain`.
pub(super) struct LoweredFactVal {
    /// Canonical lowered value.
    pub(super) value: MatchValue,
    /// Compile-time domain.
    pub(super) domain: FactDomain,
}

/// Lowered Stage-1 `Series` paired with its O(1)-propagated element `FactDomain`.
pub(super) struct LoweredFactSeries {
    /// Canonical lowered series.
    pub(super) series: Series,
    /// Domain produced by `Maximum(series)`.
    pub(super) max_domain: FactDomain,
}

/// Capture slot paired with a `SyntaxProperty` for tracking expanded Stage-1 collection reads.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct BuilderSlotPropKey {
    /// Capture slot ordinal.
    pub(super) slot: Count,
    /// Collection-valued syntax property.
    pub(super) property: SyntaxProperty,
}

/// Pure step verdict from validating one Stage-1 extract regex target expression.
pub(super) enum ExtractRegexCheck<'a> {
    /// Leaf regex target is valid.
    Valid,
    /// Unwrap one layer and validate the inner expression iteratively.
    Unwrap(&'a MatchValue),
}

/// Iterative worklist item for Stage-1 extract scalar verification.
pub(super) enum ExtractVerifyWork<'a> {
    /// Inspect one scalar value node.
    Value(&'a MatchValue),
    /// Verify one regex target expression for `CountMatches` / `DistinctMatches`.
    RegexTarget(&'a MatchValue),
}

/// Borrowed capability and clause-slot metadata used to verify Stage-1 extract scalar columns.
pub(super) struct ExtractVerifyCtx<'a> {
    /// Number of slots known before lowering the column expression.
    pub(super) initial_slots: Count,
    /// Target provider property capabilities.
    pub(super) capabilities: ProviderCapabilities,
    /// Pre-indexed map from capture slot ordinal to its structural `MatchElement`.
    pub(super) slot_elements: &'a FxHashMap<Count, MatchElement>,
    /// Multi-row collection properties already expanded by the clause's matcher conditions.
    pub(super) expanded_collections: &'a FxHashSet<BuilderSlotPropKey>,
}

/// Active step for iterative all-accepting-branches directive HIR action-group verification.
pub(super) enum DirectiveActionWork<'a> {
    /// Evaluate whether every accepting branch of `Hir` captures a recognized action group.
    Eval(&'a Hir),
    /// Return a verdict to the enclosing continuation.
    Return(DirectiveVerdict),
}

/// Continuation frame for iterative directive HIR action-group verification.
pub(super) enum DirectiveActionCont<'a> {
    /// Remaining siblings in a `Concat` (short-circuits on `Valid`).
    Concat(&'a [Hir]),
    /// Remaining branches in an `Alternation` (short-circuits on `Invalid`).
    Alt(&'a [Hir]),
}

/// Lowered Stage-1 extract column value paired with its resolved `CompareCellType`.
pub(super) struct LoweredExtractCell {
    /// Output cell domain.
    pub(super) cell_type: CompareCellType,
    /// Lowered extraction expression.
    pub(super) expr: ExtractExpr,
}

/// Lowered Stage-2 `CompareExpr` paired with its O(1)-propagated `CompareDomain`.
pub(super) struct LoweredCmpVal {
    /// Canonical lowered compare expression.
    pub(super) expr: CompareExpr,
    /// Compile-time domain.
    pub(super) domain: CompareDomain,
}

/// Closed verdict for directive regex action-group verification.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectiveVerdict {
    /// Every accepting branch of the directive regex captures a recognized action group.
    Valid,
    /// Directive regex failed to parse or had an accepting branch without a recognized action group.
    Invalid,
}
