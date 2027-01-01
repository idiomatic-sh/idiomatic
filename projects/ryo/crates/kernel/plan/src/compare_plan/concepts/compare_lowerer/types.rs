//! Passive working state, worklist frames, and intermediate structures for `compare_lowerer`.

use super::super::super::types::{CompareExpr, ComparePredicate};
use super::schema::{
    CanonExpr, HirBytePool, HirPoolSpan, JoinEdgeId, LinearCoeff, PlanCanonText, PlanTextBuf,
    PlanTextSlice,
};
use crate::pattern_plan::types::{EdgePath, MatchValue, Series, StructuralMatch, StructuralTest};
use regex_syntax::hir::{Hir, Repetition};
use rustc_hash::FxHashSet;
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;

/// Pack-scoped deduplication cache of regex and glob patterns already proven valid in one compile pass.
#[derive(Debug)]
pub struct PatternValidationCache {
    /// Byte regex patterns already verified by `regex::bytes::Regex::new`.
    pub(super) verified_byte_regexes: FxHashSet<PlanCanonText>,
    /// UTF-8 text regex patterns already verified by `regex::Regex::new`.
    pub(super) verified_text_regexes: FxHashSet<PlanCanonText>,
    /// Single glob patterns already verified after regex translation.
    pub(super) verified_globs: FxHashSet<PlanCanonText>,
}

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
    /// Reusable prerequisite set for hyperedge registration.
    pub(super) prereqs_scratch: FxHashSet<Count>,
    /// Reusable left-hand syntactic binding set for scalar equality registration.
    pub(super) left_syn_scratch: FxHashSet<Count>,
    /// Reusable right-hand syntactic binding set for scalar equality registration.
    pub(super) right_syn_scratch: FxHashSet<Count>,
}

/// One queued correlated subquery predicate together with its outer binding count.
#[derive(Clone, Copy)]
pub(super) struct SubqueryWork<'a> {
    /// Correlated predicate subtree.
    pub(super) predicate: &'a ComparePredicate,
    /// Number of visible outer bindings.
    pub(super) outer_bindings: Count,
}

/// Reusable scratch buffers threaded across correlated subquery validation iterations.
pub(super) struct SubqueryScratch<'a> {
    /// Reusable worklist for flattening top-level `And` conjuncts.
    pub(super) conj_stack: Vec<&'a ComparePredicate>,
    /// Reusable list of flattened top-level conjuncts.
    pub(super) conjuncts: Vec<&'a ComparePredicate>,
    /// Reusable predicate traversal worklist for outer-binding collection.
    pub(super) pred_stack: Vec<&'a ComparePredicate>,
    /// Reusable outer binding reference set populated per conjunct.
    pub(super) outer_refs: FxHashSet<Count>,
    /// Reusable set of visible outer binding indices (`0..outer_bindings`).
    pub(super) outer_set: FxHashSet<Count>,
}

/// Pair of left/right expressions queued during join-pair flattening.
#[derive(Clone, Copy)]
pub(super) struct TupleExprPair<'a> {
    /// Left expression.
    pub(super) left: &'a CompareExpr,
    /// Right expression.
    pub(super) right: &'a CompareExpr,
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

/// Worklist item unifying Stage-2 predicate and scalar expression regex validation in one pass.
pub(super) enum CompareRegexWork<'a> {
    /// Validate one boolean predicate node.
    Pred(&'a ComparePredicate),
    /// Validate one scalar expression node.
    Expr(&'a CompareExpr),
}
