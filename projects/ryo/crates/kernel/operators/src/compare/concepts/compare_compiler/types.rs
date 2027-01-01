//! Passive working state, frames, and intermediate structures for Stage-2 and Stage-1 compilation.

use super::super::super::schema::{
    CompiledExtractColumn, CompiledExtractSpec, ExtractRelationHeader,
};
use super::super::ir::schema::{
    ArityCount, BindingIndex, CompareBindingCount, CompareTextSlice, CompiledCompareExpr,
    CompiledComparePred, CompiledCycleSpec, CompiledEmitField, CompiledJoinKeyPair,
    CompiledJoinStep, CompiledSubquery, CycleId, ExistencePolarity, RelationId, RelationLookup,
    RelationName, StackOffset, StepIndex, SubqueryId,
};
use crate::direct_match::concepts::program_ir::schema::FactRead;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::concepts::vm_search::schema::CompiledTextRegex;
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::compare_plan::types::{
    CompareClause, CompareDistinct, CompareEmitAnchor, CompareEmitWitness, CompareExpr,
    ComparePredicate,
};
use ryo_plan::pattern_plan::types::{Comparison, MatchElement, MatchPlan, MatchValue};
use ryo_relations::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Reusable raw byte buffer for length-prefixed tuple-set key encoding.
#[repr(transparent)]
pub(super) struct TupleEncodeBuf(pub(super) Vec<u8>);

/// Post-order compiled expression value stack used during iterative `CompareExpr` lowering.
#[repr(transparent)]
pub(super) struct ExprBuildStack(pub(super) Vec<CompiledCompareExpr>);

/// Program-wide relation name catalog assigning dense validated `RelationId`s.
pub(super) struct RelationCatalog {
    /// Ordered unique relation names indexed by `RelationId`.
    pub(super) names: Vec<RelationName>,
    /// Lookup from relation name to `RelationId`.
    pub(super) by_name: BTreeMap<RelationName, RelationId>,
}

/// Clause-scoped table hoisting every nested subquery and cycle check upfront in topological post-order.
pub(super) struct ClauseHoist<'a> {
    /// Program-wide relation name catalog.
    pub(super) relations: &'a mut RelationCatalog,
    /// Hoisted antijoins, semijoins, and group-counts in topological post-order.
    pub(super) subqueries: Vec<CompiledSubquery>,
    /// Hoisted Tarjan SCC cycle specs from every reachable predicate in the clause.
    pub(super) cycles: Vec<CompiledCycleSpec>,
}

/// Input payload for compiling and hoisting one directed-graph cycle check.
pub(super) struct CycleCompileInput<'a> {
    /// Edge relation name.
    pub(super) edge_relation: RelationLookup<'a>,
    /// Source vertex column offset.
    pub(super) src_column: Count,
    /// Destination vertex column offset.
    pub(super) dst_column: Count,
    /// Starting vertex expression.
    pub(super) from_expr: &'a CompareExpr,
    /// Target vertex expression.
    pub(super) to_expr: &'a CompareExpr,
}

/// Input payload for compiling and hoisting one directed-graph reachability count check.
pub(super) struct ReachableCompileInput<'a> {
    /// Edge relation name.
    pub(super) edge_relation: RelationLookup<'a>,
    /// Source vertex column offset.
    pub(super) src_column: Count,
    /// Destination vertex column offset.
    pub(super) dst_column: Count,
    /// Starting vertex expression.
    pub(super) from_expr: &'a CompareExpr,
    /// Numeric comparison operator.
    pub(super) comparison: Comparison,
    /// Right-hand numeric threshold expression.
    pub(super) rhs: &'a CompareExpr,
}

/// Post-order stack frame for iterative expression compilation.
pub(super) enum CompileExprFrame<'a> {
    /// Compile `expr` and push onto the result stack.
    Compile(&'a CompareExpr),
    /// Combine the top `count` expressions into `CompiledCompareExpr::Tuple`.
    MakeTuple(ArityCount),
    /// Combine the top two expressions into `CompiledCompareExpr::Concat`.
    MakeConcat,
    /// Wrap the top expression in `CompiledCompareExpr::Capture`.
    MakeCapture(Arc<CompiledTextRegex>),
    /// Wrap the top expression in `CompiledCompareExpr::Lower`.
    MakeLower,
    /// Wrap the top expression in `CompiledCompareExpr::StripPrefix`.
    MakeStripPrefix(CompareTextSlice<'a>),
    /// Wrap the top expression in `CompiledCompareExpr::StripSuffix`.
    MakeStripSuffix(CompareTextSlice<'a>),
    /// Wrap the top expression in `CompiledCompareExpr::CharLen`.
    MakeCharLen,
    /// Wrap the top expression in `CompiledCompareExpr::NaturalKey`.
    MakeNaturalKey,
    /// Combine the top two expressions into `CompiledCompareExpr::Add`.
    MakeAdd,
    /// Combine the top two expressions into `CompiledCompareExpr::Subtract`.
    MakeSubtract,
}

/// Unified syntactic worklist item for collecting predicate binding references.
pub(super) enum PlanBindingItem<'a> {
    /// Predicate subtree to traverse.
    Pred(&'a ComparePredicate),
    /// Expression subtree to traverse.
    Expr(&'a CompareExpr),
}

/// Latest pipeline position where a binding slot is referenced.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LastUse {
    /// Binding is never read by any join step or clause tail.
    Never,
    /// Binding is last read during join step `idx` and can be cleared right after it.
    Step(StepIndex),
    /// Binding is read by the clause tail (emit anchor, emit fields, residuals, subqueries, cycles).
    Tail,
}

/// Unified compiled worklist item covering predicates, expressions, and hoisted subqueries.
pub(super) enum CompiledLivenessItem<'a> {
    /// Compiled predicate node.
    Pred(&'a CompiledComparePred),
    /// Compiled expression node.
    Expr(&'a CompiledCompareExpr),
    /// Compiled hoisted subquery.
    Sub(&'a CompiledSubquery),
}

/// Bundled clause-tail references read after the join pipeline completes.
pub(super) struct DownstreamRefs<'a> {
    /// Total number of outer bindings.
    pub(super) binding_count: CompareBindingCount,
    /// Initial seed binding index scanned before `steps`.
    pub(super) seed_binding: BindingIndex,
    /// Emit anchor column.
    pub(super) anchor: CompareEmitAnchor,
    /// Optional witness identity column.
    pub(super) witness: CompareEmitWitness,
    /// Structured emit fields.
    pub(super) fields: &'a [CompiledEmitField],
    /// Post-join residual predicates.
    pub(super) residuals: &'a [CompiledComparePred],
    /// Top-level hoisted subquery IDs.
    pub(super) top_subqueries: &'a [SubqueryId],
    /// Top-level hoisted cycle IDs.
    pub(super) top_cycles: &'a [CycleId],
    /// All hoisted subqueries for the clause.
    pub(super) subqueries: &'a [CompiledSubquery],
    /// All hoisted cycles for the clause.
    pub(super) cycles: &'a [CompiledCycleSpec],
}

/// Co-mutated traversal stack and latest-use table for backward liveness collection.
pub(super) struct LivenessWorkState<'a> {
    /// Reusable unified traversal stack.
    pub(super) work: Vec<CompiledLivenessItem<'a>>,
    /// Latest reference position recorded per dense outer binding slot `0..binding_count`.
    pub(super) last_use: Vec<LastUse>,
}

/// Outcome of extracting non-constant equi-join key pairs from one top-level conjunct.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EquiMatch {
    /// Conjunct does not supply any non-constant equi-join key.
    None,
    /// Conjunct was completely consumed by appended pairs.
    Full,
    /// Tuple equality supplied some connecting pairs and must also remain as a residual filter.
    Partial,
}

/// Specific subquery shape being partitioned on the unified compiler worklist.
pub(super) enum ActiveSubqueryKind {
    /// Existential `not exists` / `exists` subquery.
    Antijoin(ExistencePolarity),
    /// Aggregate `count(...)` subquery.
    GroupCount {
        /// Optional distinct column projection.
        distinct: CompareDistinct,
        /// Count comparison operator.
        comparison: Comparison,
        /// Compiled right-hand threshold expression.
        rhs: CompiledCompareExpr,
    },
}

/// Offset-indexed marker for an in-progress subquery partition backed by flat compiler stacks.
pub(super) struct ActiveSubquery {
    /// Target subquery kind.
    pub(super) kind: ActiveSubqueryKind,
    /// Interned inner relation identifier.
    pub(super) relation: RelationId,
    /// Outer binding count (also the inner row's binding slot index).
    pub(super) outer_bindings: CompareBindingCount,
    /// Base index into `sub_inner_local`.
    pub(super) inner_base: StackOffset,
    /// Base index into `sub_key_pairs`.
    pub(super) keys_base: StackOffset,
    /// Base index into `sub_residual`.
    pub(super) residual_base: StackOffset,
    /// Whether any conjunct referenced an outer binding `< outer_bindings`.
    pub(super) correlated: Flag,
}

/// Unified post-order stack frame for single-worklist predicate compilation.
pub(super) enum CompilePredFrame<'a> {
    /// Compile `pred` under `outer_bindings` and push onto `built`.
    Compile {
        /// Predicate subtree to compile.
        pred: &'a ComparePredicate,
        /// Count of outer bindings visible to `pred`.
        outer_bindings: CompareBindingCount,
    },
    /// Flatten and partition one conjunct of the top `active_subqueries` entry.
    FlattenSubqueryConjunct(&'a ComparePredicate),
    /// Validate the top `active_subqueries` entry and schedule compilation of its conjuncts.
    BeginSubqueryCompile,
    /// Combine the top two compiled predicates into `CompiledComparePred::And`.
    CombineAnd,
    /// Combine the top two compiled predicates into `CompiledComparePred::Or`.
    CombineOr,
    /// Assemble a hoisted `CompiledAntijoin` from its compiled inner-local and residual predicates.
    FinishAntijoin {
        /// Existential polarity (`Present` vs `Absent`).
        polarity: ExistencePolarity,
        /// Interned inner relation identifier.
        relation: RelationId,
        /// Binding slot assigned to the inner relation row.
        inner_binding: Count,
        /// Correlated equi-join key pairs.
        key_pairs: Vec<CompiledJoinKeyPair>,
        /// Whether the subquery references any outer binding.
        correlated: Flag,
        /// Number of compiled inner-local filters on `built`.
        inner_len: ArityCount,
        /// Number of compiled residual filters on `built`.
        residual_len: ArityCount,
    },
    /// Assemble a hoisted `CompiledGroupCount` from its compiled inner-local and residual predicates.
    FinishGroupCount {
        /// Interned inner relation identifier.
        relation: RelationId,
        /// Binding slot assigned to the inner relation row.
        inner_binding: Count,
        /// Distinctness projection for counting.
        distinct: CompareDistinct,
        /// Correlated equi-join key pairs.
        key_pairs: Vec<CompiledJoinKeyPair>,
        /// Whether the subquery references any outer binding.
        correlated: Flag,
        /// Count comparison operator.
        comparison: Comparison,
        /// Compiled count right-hand side expression.
        rhs: CompiledCompareExpr,
        /// Number of compiled inner-local filters on `built`.
        inner_len: ArityCount,
        /// Number of compiled residual filters on `built`.
        residual_len: ArityCount,
    },
}

/// Unified single-worklist predicate compiler state.
pub(super) struct PredWorkState<'a, 'b, 'c> {
    /// Clause hoist table receiving compiled subqueries and cycles.
    pub(super) hoist: &'b mut ClauseHoist<'c>,
    /// Unified post-order work stack.
    pub(super) work: Vec<CompilePredFrame<'a>>,
    /// Compiled predicate value stack.
    pub(super) built: Vec<CompiledComparePred>,
    /// Stack of active subquery partition markers.
    pub(super) active_subqueries: Vec<ActiveSubquery>,
    /// Flat stack of inner-only subquery conjuncts across active partitions.
    pub(super) sub_inner_local: Vec<&'a ComparePredicate>,
    /// Flat stack of correlated equi-join keys across active partitions.
    pub(super) sub_key_pairs: Vec<CompiledJoinKeyPair>,
    /// Flat stack of correlated residual subquery conjuncts across active partitions.
    pub(super) sub_residual: Vec<&'a ComparePredicate>,
    /// Reusable set of outer bindings `0..outer_set_len`.
    pub(super) outer_set: BTreeSet<BindingIndex>,
    /// Current cardinality of `outer_set`.
    pub(super) outer_set_len: CompareBindingCount,
}

/// Popped inner-local and residual compiled predicates taken from `PredWorkState::built`.
pub(super) struct PoppedSubqueryFilters {
    /// Compiled inner-only filters.
    pub(super) inner_local: Vec<CompiledComparePred>,
    /// Compiled correlated residual filters.
    pub(super) residual: Vec<CompiledComparePred>,
}

/// Consumption status for each top-level general conjunct during join planning.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConjunctStatus {
    /// Conjunct has not yet been consumed by a join step or post-step filter.
    Unused,
    /// Conjunct has been fully consumed.
    Consumed,
}

/// Join-schedule status for each binding slot during join planning.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingJoinStatus {
    /// Binding has not yet been scheduled into the connected join order.
    Pending,
    /// Binding is already in `joined`.
    Joined,
}

/// Completed join plan produced by connected join planning.
pub(super) struct BuiltJoinPlan {
    /// Local filters attached to `seed_binding`.
    pub(super) seed_local: Vec<CompiledComparePred>,
    /// Ordered connected hash-indexed equi-join steps.
    pub(super) steps: Vec<CompiledJoinStep>,
    /// Remaining unconsumed multi-binding predicates evaluated after all joins.
    pub(super) residuals: Vec<CompiledComparePred>,
}

/// Input arguments for building a connected equi-join plan.
pub(super) struct JoinPlanInput<'a> {
    /// Planned comparison clause.
    pub(super) clause: &'a CompareClause,
    /// Seed binding scanned first.
    pub(super) seed_binding: BindingIndex,
    /// Unassigned multi-binding general conjuncts.
    pub(super) general_conjuncts: &'a [&'a ComparePredicate],
    /// Single-binding local filters indexed by binding slot.
    pub(super) local_filters: Vec<Vec<CompiledComparePred>>,
}

/// Stateful connected join planner state threaded through step passes.
pub(super) struct JoinPlanState<'a, 'b, 'c> {
    /// Top-level multi-binding conjuncts to consume into equi-keys, post-step filters, or residuals.
    pub(super) general_conjuncts: &'a [&'a ComparePredicate],
    /// Total number of outer bindings in the clause.
    pub(super) binding_count: CompareBindingCount,
    /// Binding slots already connected into the join order.
    pub(super) joined: BTreeSet<BindingIndex>,
    /// Per-binding scheduled status.
    pub(super) binding_status: Vec<BindingJoinStatus>,
    /// Per-conjunct consumption status.
    pub(super) status: Vec<ConjunctStatus>,
    /// Reusable scratch buffer for probing candidate connectivity.
    pub(super) probe_keys_scratch: Vec<CompiledJoinKeyPair>,
    /// Reusable binding-reference set for post-step filter eligibility checks.
    pub(super) refs_scratch: BTreeSet<BindingIndex>,
    /// Clause hoist table for compiling post-step and residual predicates.
    pub(super) hoist: &'b mut ClauseHoist<'c>,
    /// Accumulated compiled join steps.
    pub(super) steps: Vec<CompiledJoinStep>,
}

/// Partitioned top-level conjuncts extracted from one `CompareClause`.
pub(super) struct PartitionedClause<'a> {
    /// Per-binding single-relation local filters.
    pub(super) local_filters: Vec<Vec<CompiledComparePred>>,
    /// Top-level hoisted subquery IDs.
    pub(super) top_subqueries: Vec<SubqueryId>,
    /// Top-level hoisted cycle IDs.
    pub(super) top_cycles: Vec<CycleId>,
    /// Multi-binding or complex conjuncts handed to join planning.
    pub(super) general: Vec<&'a ComparePredicate>,
}

/// Capture slot and syntax property pair keyed in extraction demand sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct SlotPropertyKey {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Syntax property read on `slot`.
    pub(super) property: SyntaxProperty,
}

/// Ancestor-count demand pairing a capture slot with its borrowed kind slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct AncCountDemand<'a> {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Borrowed syntax kinds counted along ancestors.
    pub(super) kinds: &'a [KindBits],
}

/// Unified single-worklist item covering extract value traversal and regex-target eligibility checks.
pub(super) enum ExtractMetaItem<'a> {
    /// Inspect an extract `MatchValue` subtree for slots, facts, demands, and inline regexes.
    Value(&'a MatchValue),
    /// Unwrap transparent modifiers and verify that a regex target is lexical or an eligible leaf fact.
    CheckRegexTarget(&'a MatchValue),
}

/// Demands discovered inside extraction column expressions that must propagate to Stage-1 compilation.
pub(super) struct ExtractColumnDemands<'a> {
    /// Ancestor-count demands required by extraction columns.
    pub(super) anc_counts: Vec<AncCountDemand<'a>>,
    /// Slots reading `MatchProperty::FieldIndex`.
    pub(super) field_index_slots: BTreeSet<Count>,
    /// Flow-fact reads requiring control-flow evaluation.
    pub(super) flow_reads: BTreeSet<SlotPropertyKey>,
}

/// Reusable analysis state across all columns of one `ExtractClause`.
pub(super) struct ExtractAnalyzeState<'a> {
    /// Collection properties already expanded by matcher conditions.
    pub(super) expanded_collections: BTreeSet<SlotPropertyKey>,
    /// Capture slot -> structural element map.
    pub(super) slot_elements: BTreeMap<BindingIndex, MatchElement>,
    /// Accumulated Stage-1 demands.
    pub(super) demands: ExtractColumnDemands<'a>,
    /// Capture slots exported by the VM.
    pub(super) exported_slots: BTreeSet<Count>,
    /// Unified traversal worklist.
    pub(super) work: Vec<ExtractMetaItem<'a>>,
    /// Per-column compiled inline regexes.
    pub(super) regexes: Vec<CompiledRegex>,
    /// Per-column deduplicated fact reads.
    pub(super) reads: BTreeSet<FactRead>,
}

/// Compiled Stage-1 clause columns, augmented `MatchPlan`, and exported VM slot list.
pub(super) struct CompiledExtractClause {
    /// Compiled column projections aligned with the target relation schema.
    pub(super) columns: Box<[CompiledExtractColumn]>,
    /// Stage-1 `MatchPlan` augmented with all extraction column demands.
    pub(super) match_plan: MatchPlan,
    /// Capture slots read by extraction columns that must remain exported by the VM.
    pub(super) exported: Box<[Count]>,
}

/// Validated Stage-1 extraction headers, augmented `MatchPlan`s, exports, and projection specs.
#[derive(Debug)]
pub struct PreparedExtractPack {
    /// Declared output relation headers.
    pub(crate) relations: Box<[ExtractRelationHeader]>,
    /// Per-clause augmented Stage-1 match plans.
    pub(crate) match_plans: Vec<MatchPlan>,
    /// Extra VM capture slots exported per clause.
    pub(crate) extra_exported: Vec<Box<[Count]>>,
    /// Per-clause compiled column projections.
    pub(crate) specs: Box<[CompiledExtractSpec]>,
}
