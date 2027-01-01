//! Strongly typed Stage-2 primitives and precompiled expression, predicate, join, and subquery IR.

use crate::direct_match::concepts::vm_search::schema::CompiledTextRegex;
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_plan::compare_plan::types::{
    CompareColumnRef, CompareDistinct, CompareEmitAnchor, CompareEmitWitness,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::table::types::Count;
use std::borrow::Cow;
use std::sync::Arc;

/// Dense validated relation identifier indexing `EvalProgram::relations`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RelationId(pub(crate) usize);

/// Dense hoisted subquery identifier indexing `CompiledCompareClause::subqueries`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SubqueryId(pub(crate) usize);

/// Dense hoisted cycle-check identifier indexing `CompiledCompareClause::cycles`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CycleId(pub(crate) usize);

/// Dense outer or inner relation binding slot index (`0..binding_count`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BindingIndex(pub(crate) usize);

/// Cardinality of visible outer bindings in a comparison clause or subquery.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompareBindingCount(pub(crate) usize);

/// Zero-based column offset inside a relation row.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ColumnIndex(pub(crate) usize);

/// Zero-based row offset inside a relation table.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RowIndex(pub(crate) usize);

/// Dense hash-bucket identifier inside a subquery bucket index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BucketId(pub(crate) usize);

/// Zero-based index into `CompiledCompareClause::join_steps`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StepIndex(pub(crate) usize);

/// Element count for tuples, stack reductions, and filter slices.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ArityCount(pub(crate) usize);

/// Base stack offset tracking active partitions on flat compiler stacks.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StackOffset(pub(crate) usize);

/// Dense vertex identifier inside a directed graph or Tarjan SCC index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodeId(pub(crate) usize);

/// Next outgoing edge cursor inside a vertex adjacency list.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct EdgePos(pub(crate) usize);

/// Strongly-connected-component identifier assigned by Tarjan's algorithm.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SccId(pub(crate) u32);

/// One-based Tarjan DFS discovery or lowlink timestamp (`0` denotes unvisited).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DiscoveryTime(pub(crate) u32);

/// Number of vertices belonging to one strongly connected component.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SccSize(pub(crate) u32);

/// Signed 64-bit scalar integer used in compiled literals, evaluation, and counts.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ScalarInt(pub(crate) i64);

/// Probe, fanout, or intermediate-row counter tracked by execution budgets.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ProbeCount(pub(crate) usize);

/// Unicode scalar character count produced by `char_len`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CharCount(pub(crate) usize);

/// UTF-8 byte cursor used during single-pass natural-key scanning.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NaturalKeyPos(pub(crate) usize);

/// Owned relation name key stored in compiler catalogs.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RelationName(pub(crate) Box<str>);

/// Borrowed relation name lookup key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RelationLookup<'a>(pub(crate) &'a str);

/// Owned output field name emitted on each `EvalHit`.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FieldName(pub(crate) Box<str>);

/// Immutable shared UTF-8 text literal or affix stored in compiled expressions.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TextAtom(pub(crate) Arc<str>);

/// Owned normalized UTF-8 string key used in pre-indexed sets and join keys.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TextKey(pub(crate) Box<str>);

/// Borrowed UTF-8 text input for Stage-2 compiler and evaluator text helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompareTextSlice<'a>(pub(crate) &'a str);

/// Borrowed or owned UTF-8 text flowing through runtime expression evaluation.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TextCow<'a>(pub(crate) Cow<'a, str>);

/// Owned UTF-8 string produced by scalar text transformations.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TextOwned(pub(crate) String);

/// Length-prefixed binary encoding of a string tuple for exact membership lookup.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct EncodedTuple(pub(crate) Box<[u8]>);

/// Precompiled Stage-2 scalar expression (zero regex compilation during execution).
#[derive(Debug)]
pub(crate) enum CompiledCompareExpr {
    /// Read one column from a bound relation row.
    Column(CompareColumnRef),
    /// Constant UTF-8 text literal.
    Text(TextAtom),
    /// Constant signed 64-bit integer literal.
    Number(ScalarInt),
    /// Tuple of compiled scalar expressions.
    Tuple(Vec<Self>),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Extract capture group 1 (or group 0 when ungrouped) via precompiled regex.
    Capture(Box<Self>, Arc<CompiledTextRegex>),
    /// Lowercase a text expression.
    Lower(Box<Self>),
    /// Strip an exact prefix.
    StripPrefix(Box<Self>, TextAtom),
    /// Strip an exact suffix.
    StripSuffix(Box<Self>, TextAtom),
    /// Unicode character length.
    CharLen(Box<Self>),
    /// Natural sort key encoding embedded ASCII digit runs.
    NaturalKey(Box<Self>),
    /// Checked integer addition.
    Add(Box<Self>, Box<Self>),
    /// Checked integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Pre-indexed right-hand matcher for regex, glob, or membership comparisons.
#[derive(Clone, Debug)]
pub(crate) enum CompiledCompareMatcher {
    /// Direct scalar comparison (`=`, `!=`, `<`, `<=`, `>`, `>=`, `starts_with`, `ends_with`).
    Scalar(CompiledCompareExpr),
    /// Precompiled regex (`matches`, `excludes`, `glob`, `not glob`).
    Regex(Box<CompiledTextRegex>),
    /// Empty glob set that matches zero strings (positive `glob` is false, `not glob` is true).
    NeverMatch,
    /// Pre-indexed exact string set (`in`, `not in`).
    TextSet(Box<FxHashSet<TextKey>>),
    /// Pre-indexed exact integer set (`in`, `not in`).
    NumberSet(Box<FxHashSet<ScalarInt>>),
    /// Pre-indexed length-prefixed string tuple set (`in`, `not in`).
    TupleSet(Box<FxHashSet<EncodedTuple>>),
}

/// Precompiled scalar comparison.
#[derive(Clone, Debug)]
pub(crate) struct CompiledCompareComparison {
    /// Left operand.
    pub(crate) left: CompiledCompareExpr,
    /// Comparison operator.
    pub(crate) comparison: Comparison,
    /// Right operand or pre-indexed matcher.
    pub(crate) matcher: CompiledCompareMatcher,
}

/// Precompiled boolean predicate tree probing immutable prebuilt indexes (zero per-row index builds).
#[derive(Debug)]
pub(crate) enum CompiledComparePred {
    /// Always true.
    True,
    /// Logical conjunction.
    And(Box<Self>, Box<Self>),
    /// Logical disjunction.
    Or(Box<Self>, Box<Self>),
    /// Precompiled scalar comparison.
    Compare(Arc<CompiledCompareComparison>),
    /// Probe one prebuilt hoisted antijoin, semijoin, or group-count index.
    Subquery(SubqueryId),
    /// Probe one prebuilt hoisted Tarjan SCC cycle check.
    Cycle(CycleId),
}

/// One equi-join key pair `(probe_expr, build_expr)` connecting already-joined bindings to a new binding.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinKeyPair {
    /// Expression evaluated against already-joined outer bindings.
    pub(crate) probe_expr: CompiledCompareExpr,
    /// Expression evaluated against the newly indexed relation row.
    pub(crate) build_expr: CompiledCompareExpr,
}

/// Execution mode for a hash-indexed join step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinStepMode {
    /// Right binding is referenced downstream; materialize matching pairs.
    InnerJoin,
    /// Right binding is never referenced after this step; deduplicate/semi-join without pair blowup.
    SemiJoin,
}

/// One O(N + M) hash-indexed equi-join step connecting a new binding into the active join tuple.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinStep {
    /// Target binding slot index (`0..binding_count`).
    pub(crate) right_binding: Count,
    /// Target validated relation ID.
    pub(crate) right_relation: RelationId,
    /// Inner join vs deduplicated semi-join mode.
    pub(crate) mode: JoinStepMode,
    /// Single-binding filters evaluated while building the hash table.
    pub(crate) right_local_filters: Vec<CompiledComparePred>,
    /// One or more non-constant equi-join key pairs (never empty).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Multi-binding residual predicates evaluated eagerly after probing this step.
    pub(crate) post_step_filters: Vec<CompiledComparePred>,
    /// Already-bound slots that become dead immediately after this step and are cleared + deduplicated.
    pub(crate) clear_after: Vec<Count>,
}

/// Polarity of a compiled `not exists` vs `exists` probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExistencePolarity {
    /// Require no matching inner row (`not exists`).
    Absent,
    /// Require at least one matching inner row (`exists`).
    Present,
}

/// Precompiled hash-indexed antijoin (`not exists`) or semijoin (`exists`).
#[derive(Clone, Debug)]
pub(crate) struct CompiledAntijoin {
    /// Polarity (`Absent` for `not exists`, `Present` for `exists`).
    pub(crate) polarity: ExistencePolarity,
    /// Inner validated relation ID.
    pub(crate) relation: RelationId,
    /// Binding index used by the inner row inside `inner_local_filters` / `residual` / `build_expr`.
    pub(crate) inner_binding: Count,
    /// Filters referencing only the inner binding (evaluated once during hash build).
    pub(crate) inner_local_filters: Vec<CompiledComparePred>,
    /// Correlated equi-join keys (empty only when `correlated == Flag::Lowered`).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Residual correlated predicates checked only within the matching hash bucket.
    pub(crate) residual: Vec<CompiledComparePred>,
    /// Whether this probe correlates with outer bindings.
    pub(crate) correlated: Flag,
}

/// Precompiled single-pass O(N) hash-bucketed group-count predicate.
#[derive(Clone, Debug)]
pub(crate) struct CompiledGroupCount {
    /// Inner validated relation ID.
    pub(crate) relation: RelationId,
    /// Binding index used by the inner row.
    pub(crate) inner_binding: Count,
    /// Optional distinct column index on the inner relation.
    pub(crate) distinct: CompareDistinct,
    /// Filters referencing only the inner binding (evaluated once during aggregation).
    pub(crate) inner_local_filters: Vec<CompiledComparePred>,
    /// Correlated equi-join keys (empty only when `correlated == Flag::Lowered`).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Residual correlated predicates checked only within the matching hash bucket.
    pub(crate) residual: Vec<CompiledComparePred>,
    /// Whether this aggregation correlates with outer bindings.
    pub(crate) correlated: Flag,
    /// Numeric comparison operator against `rhs`.
    pub(crate) comparison: Comparison,
    /// Right-hand numeric expression evaluated against outer bindings.
    pub(crate) rhs: CompiledCompareExpr,
}

/// One hoisted subquery specification built once per clause execution in topological post-order.
#[derive(Clone, Debug)]
pub(crate) enum CompiledSubquery {
    /// Hash-indexed antijoin or semijoin.
    Antijoin(CompiledAntijoin),
    /// Hash-bucketed group-count aggregate.
    GroupCount(CompiledGroupCount),
}

/// Precompiled directed-graph predicate (`cyclic(...)` or `reachable_count(...)`).
#[derive(Clone, Debug)]
pub(crate) enum CompiledCycleSpec {
    /// Tarjan SCC directed-graph cycle check (`cyclic(from, to)`).
    Cyclic {
        /// Edge relation validated ID.
        edge_relation: RelationId,
        /// Source vertex column index.
        src_column: Count,
        /// Destination vertex column index.
        dst_column: Count,
        /// Starting vertex expression evaluated on outer bindings.
        from_expr: CompiledCompareExpr,
        /// Target vertex expression evaluated on outer bindings.
        to_expr: CompiledCompareExpr,
    },
    /// Cached BFS distinct reachable destination vertex count check.
    ReachableCount {
        /// Edge relation validated ID.
        edge_relation: RelationId,
        /// Source vertex column index.
        src_column: Count,
        /// Destination vertex column index.
        dst_column: Count,
        /// Starting vertex expression evaluated on outer bindings.
        from_expr: CompiledCompareExpr,
        /// Numeric comparison operator applied to the distinct reachable count.
        comparison: Comparison,
        /// Right-hand numeric threshold expression evaluated on outer bindings.
        rhs: CompiledCompareExpr,
    },
}

/// One precompiled output field attached to each `EvalHit`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledEmitField {
    /// Output field key.
    pub(crate) name: FieldName,
    /// Expression computing the emitted cell.
    pub(crate) expr: CompiledCompareExpr,
}

/// One compiled Stage-2 comparison clause inside a `EvalProgram`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledCompareClause {
    /// Zero-based rule ordinal owning this clause.
    pub(crate) rule: Count,
    /// Total number of outer relation bindings (`>= 1`).
    pub(crate) binding_count: Count,
    /// Seed binding index (`0..binding_count`) scanned first (chosen from emit anchor for semi-join optimality).
    pub(crate) seed_binding: Count,
    /// Validated relation ID for `seed_binding`.
    pub(crate) seed_relation: RelationId,
    /// Local filters pushed down to `seed_binding`.
    pub(crate) seed_local_filters: Box<[CompiledComparePred]>,
    /// Ordered hash-indexed equi-join steps joining remaining bindings.
    pub(crate) join_steps: Box<[CompiledJoinStep]>,
    /// All hoisted subqueries (top-level and nested inside `Or`/`And`/filters) in topological post-order.
    pub(crate) subqueries: Box<[CompiledSubquery]>,
    /// All hoisted cycle checks (top-level and nested inside `Or`/`And`/subqueries/filters).
    pub(crate) cycles: Box<[CompiledCycleSpec]>,
    /// Top-level subquery IDs evaluated as conjuncts after joins.
    pub(crate) top_subqueries: Box<[SubqueryId]>,
    /// Top-level cycle IDs evaluated as conjuncts after joins.
    pub(crate) top_cycles: Box<[CycleId]>,
    /// Remaining top-level predicates evaluated after join steps.
    pub(crate) residual_predicates: Box<[CompiledComparePred]>,
    /// Anchor column supplying `(file, span)` for emitted `EvalHit`s.
    pub(crate) anchor: CompareEmitAnchor,
    /// Optional witness identity column preserving Stage-1 cardinality through deduplication.
    pub(crate) witness: CompareEmitWitness,
    /// Structured payload fields attached to each `EvalHit`.
    pub(crate) fields: Box<[CompiledEmitField]>,
}
