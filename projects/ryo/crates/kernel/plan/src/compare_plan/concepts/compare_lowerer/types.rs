//! Passive working state, worklist frames, and intermediate structures for `compare_lowerer`.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{
    CompareDistinct, CompareExpr, ComparePredicate, ExtractClause, ParamValue, RelationSchema,
};
use super::schema::{
    CanonExpr, HirBytePool, HirPoolSpan, JoinEdgeId, LinearCoeff, PlanCanonText, PlanTextBuf,
    PlanTextSlice,
};
use crate::pattern_plan::types::{
    Comparison, EdgePath, MatchValue, Series, StructuralMatch, StructuralTest,
};
use regex_syntax::hir::{Hir, Repetition};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities, SyntaxProperty};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ParamType, QueryProgram, WrittenCompareBinding, WrittenComparePredicate,
    WrittenDistinctSpec, WrittenOptionalPredicate, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Worklist item for iterative `StructuralMatch` capability checking.
pub(super) enum ShapeCapWork<'a> {
    /// Inspect one structural match node and enqueue its edges.
    Shape(&'a StructuralMatch),
    /// Inspect wrapper-branch tests attached to an edge.
    Through(&'a EdgePath),
}

/// Closed capture slot lookup for root dispatch-condition inspection.
#[derive(Clone, Copy)]
pub(super) enum RootSlot {
    /// Root is not captured into a slot.
    Absent,
    /// Root is captured into this slot index.
    Slot(Count),
}

/// Closed binary verdict for physical discriminator detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DiscriminatorStatus {
    /// No indexable discriminator found.
    Absent,
    /// At least one indexable physical discriminator is present.
    Present,
}

/// Worklist item for iterative `MatchValue`/`Series` capability checking.
pub(super) enum CapWork<'a> {
    /// Inspect a scalar or aggregate `MatchValue`.
    Value(&'a MatchValue),
    /// Inspect a `Series` expression inside an aggregate.
    Series(&'a Series),
}

/// Read-only lowering context threaded through Stage-1 extraction lowering helpers.
#[derive(Clone, Copy)]
pub(super) struct ExtractCtx<'a> {
    /// Parsed and parameter-substituted query program.
    pub(super) program: &'a QueryProgram,
    /// Target language grammar vocabulary.
    pub(super) vocabulary: &'a KindVocabulary,
    /// Number of AST node kinds preceding token kinds in `vocabulary`.
    pub(super) node_count: Count,
    /// Target provider's compile-time capability contract.
    pub(super) capabilities: ProviderCapabilities,
}

/// Mutable accumulators threaded through Stage-1 extraction lowering.
pub(super) struct ExtractAccum {
    /// Lowered Stage-1 extraction clauses.
    pub(super) clauses: Vec<ExtractClause>,
    /// Deduplicated relation schemas keyed by relation name.
    pub(super) schema_by_rel: BTreeMap<WordText, RelationSchema>,
    /// Deterministic declaration order of extracted relations.
    pub(super) extracted_order: Vec<WordText>,
}

/// Capture slot and syntax property pair keyed in expanded-collection sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ExtractSlotProp {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Multi-item collection syntax property.
    pub(super) property: SyntaxProperty,
}

/// Closed eligibility classification for regex-bearing extract expressions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExtractRegexTarget {
    /// Lexical token, line/file text, gap, or bounded leaf string fact.
    Allowed,
    /// Compound AST node text or ineligible property.
    Refused,
}

/// Closed classification for whether a syntax property produces a multi-row collection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionPropKind {
    /// Single-value property.
    Scalar,
    /// Multi-item collection property that requires condition expansion before scalar projection.
    Collection,
}

/// Worklist step for unified single-pass `ExtractExpr::Scalar` validation.
pub(super) enum ScalarWalkStep<'a> {
    /// Validate general projection support on `MatchValue`.
    Value(&'a MatchValue),
    /// Peel wrapper functions and verify regex target eligibility before compiling `pattern`.
    RegexTarget {
        /// Target expression under regex inspection.
        target: &'a MatchValue,
        /// Regex pattern string.
        pattern: PlanTextSlice<'a>,
    },
}

/// Closed validation outcome for one `ExtractExpr::Scalar` walk.
pub(super) enum ExtractScalarFault {
    /// Expression is valid.
    Ok,
    /// Expression applies regex operations to an ineligible compound AST target.
    PatternElement,
    /// Expression projects an unsupported or unexpanded collection value.
    InvalidColumn,
    /// Regex failed byte-regex compilation or safety validation.
    InvalidRegex(ComparePlanError),
}

/// Worklist step for iterative post-order expression canonicalization.
pub(super) enum CanonWork<'a> {
    /// Descend into a `CompareExpr`.
    Visit(&'a CompareExpr),
    /// Combine the last `Count` canonicalized items into a `Tuple`.
    BuildTuple(Count),
    /// Fold the top two canonicalized operands into `Concat`.
    BuildConcat,
    /// Fold a `Capture` over the top canonicalized operand.
    BuildCapture(PlanTextSlice<'a>),
    /// Fold a `Lower` over the top canonicalized operand.
    BuildLower,
    /// Fold a `StripPrefix` over the top canonicalized operand.
    BuildStripPrefix(PlanTextSlice<'a>),
    /// Fold a `StripSuffix` over the top canonicalized operand.
    BuildStripSuffix(PlanTextSlice<'a>),
    /// Fold a `CharLen` over the top canonicalized operand.
    BuildCharLen,
    /// Wrap the top canonicalized operand in `NaturalKey`.
    BuildNaturalKey,
    /// Combine the top two canonicalized operands as `lhs + sign * rhs`.
    BuildLinear(LinearCoeff),
}

/// Cohesive work state for iterative post-order expression canonicalization.
pub(super) struct CanonWorkState<'a> {
    /// Explicit post-order work stack.
    pub(super) work: Vec<CanonWork<'a>>,
    /// Evaluated canonical operand stack.
    pub(super) values: Vec<CanonExpr>,
}

/// Mutable accumulator for normalizing additive/subtractive integer combinations.
pub(super) struct LinearAcc {
    /// Folded integer constant term.
    pub(super) offset: LinearCoeff,
    /// Map from canonical base term to accumulated signed coefficient.
    pub(super) coeff_map: BTreeMap<CanonExpr, LinearCoeff>,
}

/// Closed state tracking whether the concatenation scratch buffer holds pending text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextRunState {
    /// No pending text literal run in the scratch buffer.
    Empty,
    /// Scratch buffer holds one or more merged text literals.
    Pending,
}

/// Single-buffer streaming folder merging adjacent text literals in flattened concatenations.
pub(super) struct ConcatFolder {
    /// Folded output parts.
    pub(super) folded: Vec<CanonExpr>,
    /// Coalesced adjacent text literal run.
    pub(super) text_buf: PlanTextBuf,
    /// Whether `text_buf` holds pending text.
    pub(super) text_run: TextRunState,
}

/// Closed verdict for whether a join condition or correlation check succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JoinVerdict {
    /// Condition did not hold.
    No,
    /// Condition held.
    Yes,
}

/// Reachability state of one binding in the join hypergraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingReach {
    /// Binding has not yet been reached from binding 0.
    Unreached,
    /// Binding is reachable from binding 0 via non-constant equi-join keys.
    Reached,
}

/// Directed hypergraph encoding `probe_bindings -> target_binding` equi-join dependencies.
pub(super) struct JoinGraph {
    /// For each binding `u`, hyperedge indices that require `u` in their probe set.
    pub(super) dependents: Vec<Vec<JoinEdgeId>>,
    /// Number of unjoined prerequisite bindings remaining for each hyperedge.
    pub(super) remaining_prereqs: Vec<Count>,
    /// Target binding unlocked once `remaining_prereqs[edge_id]` reaches zero.
    pub(super) targets: Vec<Count>,
    /// Reachability status for each binding.
    pub(super) reached: Vec<BindingReach>,
    /// Count of bindings reached so far.
    pub(super) joined_count: Count,
    /// Worklist of newly reached bindings whose outgoing edges await propagation.
    pub(super) ready: Vec<Count>,
}

/// One queued correlated subquery predicate together with its outer binding count.
#[derive(Clone, Copy)]
pub(super) struct SubqueryWork<'a> {
    /// Correlated predicate subtree.
    pub(super) predicate: &'a ComparePredicate,
    /// Number of visible outer bindings.
    pub(super) outer_bindings: Count,
}

/// Static expression value domain in Stage-2 `compare` queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExprDomain {
    /// Text or file path string.
    TextLike,
    /// Signed 64-bit integer.
    Number,
    /// File-qualified byte span.
    Span,
    /// Fixed-arity tuple of scalars.
    Tuple(Count),
}

/// Affix side for `strip_prefix` / `strip_suffix`.
#[derive(Clone, Copy)]
pub(super) enum StripSide {
    /// Strip prefix.
    Prefix,
    /// Strip suffix.
    Suffix,
}

/// Closed order classification for tuple comparisons.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TupleOrdering {
    /// Equality / set membership comparison.
    Unordered,
    /// Ordering comparison (`<`, `<=`, `>`, `>=`).
    Ordered,
}

/// One visible binding entry in `CompareEnv` pairing an alias with its relation schema.
pub(super) struct BoundCompareAlias<'a> {
    /// Written alias name.
    pub(super) alias: WordText,
    /// Referenced relation schema.
    pub(super) schema: &'a RelationSchema,
}

/// Active binding scope during Stage-2 lowering.
pub(super) struct CompareEnv<'a> {
    /// All known relations (hosted + Stage-1 extracted).
    pub(super) schemas: &'a BTreeMap<PlanTextSlice<'a>, &'a RelationSchema>,
    /// Declared `const` aliases available in the query.
    pub(super) consts: &'a [ConstDefinition],
    /// Ordered visible bindings (`alias -> schema`).
    pub(super) bindings: Vec<BoundCompareAlias<'a>>,
}

/// Unary text function kind lowered in Stage-2 scalar expressions.
#[derive(Clone, Copy)]
pub(super) enum UnaryTextOp {
    /// Lowercase text.
    Lower,
    /// Character count.
    Len,
    /// Natural sort key.
    NaturalKey,
}

/// Closed arithmetic operator kind.
#[derive(Clone, Copy)]
pub(super) enum ArithmeticOp {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
}

/// Worklist step for iterative post-order Stage-2 expression lowering over owned `WrittenValue`.
pub(super) enum LowerExprWork {
    /// Descend into a `WrittenValue`.
    Visit(WrittenValue),
    /// Combine the last `Count` expressions into a `Tuple`.
    BuildTuple(Count),
    /// Combine the top two expressions into an `Add` or `Subtract`.
    BuildArithmetic(ArithmeticOp),
    /// Left-fold the last `Count` text expressions into `Concat`.
    BuildConcat(Count),
    /// Validate and wrap the top text expression in `Capture`.
    BuildCapture(WordText),
    /// Wrap the top text expression in `StripPrefix` or `StripSuffix`.
    BuildStrip(WordText, StripSide),
    /// Wrap the top text expression in `Lower`, `CharLen`, or `NaturalKey`.
    BuildUnaryText(UnaryTextOp),
}

/// Cohesive work state for iterative post-order Stage-2 expression lowering.
pub(super) struct LowerExprState {
    /// Explicit post-order work stack.
    pub(super) work: Vec<LowerExprWork>,
    /// Lowered expression operand stack.
    pub(super) values: Vec<CompareExpr>,
}

/// Pair of left/right expressions queued during join-pair flattening or tuple validation.
#[derive(Clone, Copy)]
pub(super) struct TupleExprPair<'a> {
    /// Left expression.
    pub(super) left: &'a CompareExpr,
    /// Right expression.
    pub(super) right: &'a CompareExpr,
}

/// Worklist item for single-loop iterative tuple-domain validation.
#[derive(Clone, Copy)]
pub(super) enum TupleCheckItem<'a> {
    /// Validate element-wise compatibility between two tuple expressions or scalar items.
    Pair(TupleExprPair<'a>),
    /// Validate that a single tuple element has `ExprDomain::TextLike`.
    TextOnly(&'a CompareExpr),
}

/// Validated `count(...)` header prepared before visiting the inner subquery predicate.
pub(super) struct PreparedCount {
    /// Scanned relation name.
    pub(super) relation: WordText,
    /// Lowered distinct specification.
    pub(super) distinct: CompareDistinct,
    /// Comparison operator against `rhs`.
    pub(super) comparison: Comparison,
    /// Lowered numeric right-hand expression.
    pub(super) rhs: CompareExpr,
}

/// Worklist step for iterative post-order Stage-2 predicate lowering over owned predicates.
pub(super) enum LowerPredWork {
    /// Descend into a `WrittenComparePredicate`.
    Visit(WrittenComparePredicate),
    /// Descend into a `WrittenOptionalPredicate`.
    VisitOpt(WrittenOptionalPredicate),
    /// Combine the top two lowered predicates into `And`.
    BuildAnd,
    /// Combine the top two lowered predicates into `Or`.
    BuildOr,
    /// Pop the inner binding and build a `NotExists` predicate.
    BuildNotExists(WordText),
    /// Pop the inner binding and build an `Exists` predicate.
    BuildExists(WordText),
    /// Pop the inner binding and build a `Count` predicate.
    BuildCount(Box<PreparedCount>),
}

/// Cohesive work state for iterative post-order Stage-2 predicate lowering.
pub(super) struct LowerPredState {
    /// Explicit post-order work stack.
    pub(super) work: Vec<LowerPredWork>,
    /// Lowered predicate operand stack.
    pub(super) results: Vec<ComparePredicate>,
}

/// Worklist item for iterative `StructuralMatch` regex validation (one test per item).
pub(super) enum RegexShapeWork<'a> {
    /// Validate one structural match node's tests and enqueue its edges.
    Shape(&'a StructuralMatch),
    /// Validate one individual `StructuralTest`.
    Test(&'a StructuralTest),
}

/// Classification of the string output produced by a regex `capture(expr, pattern)` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CaptureConstancy {
    /// Capture group can produce at least two distinct output strings across inputs.
    Dynamic,
    /// Capture group can match at most one fixed UTF-8 string across all inputs.
    ConstantText(PlanCanonText),
    /// Capture group can never match or only produces one fixed non-UTF-8 / oversized byte sequence.
    ConstantOpaque,
}

/// Worklist step for iterative post-order HIR constancy evaluation.
pub(super) enum HirEvalWork<'a> {
    /// Descend into a HIR sub-expression.
    Visit(&'a Hir),
    /// Combine the last `Count` evaluation results as a concatenation.
    FinishConcat(Count),
    /// Combine the last `Count` evaluation results as an alternation.
    FinishAlternation(Count),
    /// Combine the top evaluation result with a repetition envelope.
    FinishRepetition(&'a Repetition),
}

/// Internal HIR evaluation lattice for constant-output analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HirConstEval {
    /// Sub-expression can produce at least two distinct byte sequences.
    Dynamic,
    /// Sub-expression has an empty language (matches no string at all).
    Unmatchable,
    /// Sub-expression matches at most one exact byte sequence stored in `pool`.
    Exact(HirPoolSpan),
    /// Sub-expression matches at most one fixed byte sequence exceeding `MAX_CONST_EXPAND_BYTES`.
    FixedOversized,
}

/// Cohesive evaluation stack and shared byte pool for iterative post-order HIR constancy analysis.
pub(super) struct HirEvalStack {
    /// Evaluated operand stack.
    pub(super) values: Vec<HirConstEval>,
    /// Shared byte arena storing exact constant byte sequences without per-node allocations.
    pub(super) pool: HirBytePool,
}

/// Validated parameter binding map keyed by declared parameter name.
pub(super) struct BoundParams<'a> {
    /// Declared parameter types from the query header.
    pub(super) declared: BTreeMap<PlanTextSlice<'a>, ParamType>,
    /// Caller-supplied values verified against `declared`.
    pub(super) values: BTreeMap<PlanTextSlice<'a>, &'a ParamValue>,
}

/// Closed validation fault recorded while checking declared parameter bindings.
pub(super) enum ParamBindFault<'a> {
    /// All inspected declarations matched their bindings.
    Ok,
    /// Two parameter declarations shared the same name.
    Duplicate(&'a WordText),
    /// A declared parameter had no caller-supplied binding.
    Missing(&'a WordText),
    /// A caller-supplied binding had the wrong `ParamType`.
    TypeMismatch(&'a WordText),
}

/// Owned `count(...)` header preserved across iterative predicate parameter substitution.
pub(super) struct SubCountHeader {
    /// Correlated binding header.
    pub(super) binding: WrittenCompareBinding,
    /// Distinct specification.
    pub(super) distinct: WrittenDistinctSpec,
    /// Numeric comparison operator.
    pub(super) operator: WordText,
    /// Right-hand numeric expression.
    pub(super) rhs: WrittenValue,
}

/// Worklist step for iterative post-order Stage-2 predicate substitution over owned predicates.
pub(super) enum SubPredWork {
    /// Descend into a `WrittenComparePredicate`.
    Visit(WrittenComparePredicate),
    /// Descend into a `WrittenOptionalPredicate`.
    VisitOpt(WrittenOptionalPredicate),
    /// Combine the top two predicates into an `And`.
    BuildAnd,
    /// Combine the top two predicates into an `Or`.
    BuildOr,
    /// Wrap the top predicate into `WrittenOptionalPredicate::Predicate`.
    BuildOptPredicate,
    /// Build a `NotExists` predicate from the top optional predicate.
    BuildNotExists(WrittenCompareBinding),
    /// Build an `Exists` predicate from the top optional predicate.
    BuildExists(WrittenCompareBinding),
    /// Build a `Count` predicate from the top optional predicate.
    BuildCount(Box<SubCountHeader>),
}

/// Cohesive work state for iterative post-order Stage-2 predicate substitution.
pub(super) struct SubPredState {
    /// Explicit post-order work stack.
    pub(super) work: Vec<SubPredWork>,
    /// Substituted predicate operand stack.
    pub(super) preds: Vec<WrittenComparePredicate>,
    /// Substituted optional predicate operand stack.
    pub(super) opt_preds: Vec<WrittenOptionalPredicate>,
}

/// Worklist step for iterative post-order `WrittenValue` substitution over owned values.
pub(super) enum SubValueWork {
    /// Descend into a `WrittenValue` node.
    Visit(WrittenValue),
    /// Combine the last `Count` substituted items into a `Tuple`.
    BuildTuple(Count),
    /// Combine the last `Count` substituted arguments into a `Call`.
    BuildCall(WordText, Count),
    /// Combine the top two substituted operands into an `Add`.
    BuildAdd,
    /// Combine the top two substituted operands into a `Subtract`.
    BuildSubtract,
}

/// Worklist item unifying Stage-2 predicate and scalar expression regex validation in one pass.
pub(super) enum CompareRegexWork<'a> {
    /// Validate one boolean predicate node.
    Pred(&'a ComparePredicate),
    /// Validate one scalar expression node.
    Expr(&'a CompareExpr),
}
