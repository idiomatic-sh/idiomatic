//! Passive runtime values, index containers, stack frames, and execution state for Stage-2 evaluation.

use super::super::super::schema::{EvalHit, EvalRow, RelationSet};
use super::super::ir::schema::{
    ArityCount, BucketId, ColumnIndex, CompareTextSlice, CompiledAntijoin, CompiledCompareExpr,
    CompiledComparePred, CompiledCycleSpec, CompiledGroupCount, CompiledSubquery, DiscoveryTime,
    EdgePos, NaturalKeyPos, NodeId, ProbeCount, RelationId, RowIndex, ScalarInt, SccId, SccSize,
    SubqueryId, TextKey,
};
use super::schema::EvalValue;
use crate::direct_match::concepts::vm_search::schema::CompiledTextRegex;
use crate::direct_match::schema::NodeIdentity;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{Flag, Offset};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Post-order evaluated value stack used during iterative expression evaluation.
#[repr(transparent)]
pub(super) struct EvalValStack<'a>(pub(super) Vec<EvalValue<'a>>);

/// Zero-based candidate cursor index inside a bucket or conjunctive slice frame.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CursorPos(pub(super) usize);

/// Scratch string builder for single-pass natural-key encoding.
#[repr(transparent)]
pub(super) struct NaturalKeyBuf(pub(super) String);

/// Normalized hashable key cell (`Text` and `File` share `KeyCell::Str` for cross-column joins).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum KeyCell {
    /// UTF-8 string value (normalized from `EvalCell::Text` or `EvalCell::File`).
    Str(TextKey),
    /// Signed 64-bit integer value.
    Num(ScalarInt),
    /// File-qualified byte span.
    Span {
        /// File path.
        file: TextKey,
        /// Inclusive start byte offset.
        start: Offset,
        /// Exclusive end byte offset.
        end: Offset,
    },
    /// Stage-1 node/token witness identity.
    Witness(NodeIdentity),
}

/// Outcome of converting a `EvalCell` into a hashable `KeyCell`.
pub(super) enum KeyCellOutcome {
    /// Cell had a concrete hashable value.
    Cell(KeyCell),
    /// Cell was `EvalCell::Absent`.
    Absent,
}

/// Composite hash key over one or more equi-join key expressions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct JoinKey(pub(super) Box<[KeyCell]>);

/// Result of computing a composite hash key over a row tuple.
pub(super) enum KeyOutcome {
    /// Every key expression produced a concrete key cell.
    Ready(JoinKey),
    /// At least one key expression was absent (row cannot participate in the equi-join).
    Absent,
}

/// Which side of each key pair (`probe_expr` vs `build_expr`) to evaluate for a composite `JoinKey`.
#[derive(Clone, Copy)]
pub(super) enum KeySide {
    /// Evaluate `pair.probe_expr` against outer/joined rows.
    Probe,
    /// Evaluate `pair.build_expr` against the newly indexed row.
    Build,
}

/// Row slice currently bound to indices `0..rows.len()` during Stage-2 execution.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BoundRow<'a> {
    /// Unassigned binding slot.
    Empty,
    /// Bound reference to one `EvalRow`.
    Row(&'a EvalRow),
}

/// Number of binding slots per tuple in a flattened [`TupleBatch`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TupleWidth(pub(super) usize);

/// Flat row-major batch of bound-row tuples (`width` slots per tuple, zero per-row allocations).
pub(super) struct TupleBatch<'a> {
    /// Number of binding slots per tuple.
    pub(super) width: TupleWidth,
    /// Contiguous row-major cells (`cells.len() == row_count * width.0`).
    pub(super) cells: Vec<BoundRow<'a>>,
}

/// Active digit-run scanner state for single-pass natural-key encoding.
#[derive(Clone, Copy)]
pub(super) enum DigitRun {
    /// Currently outside an ASCII digit run.
    Outside,
    /// Currently inside an ASCII digit run starting at byte offset `start`.
    Inside(NaturalKeyPos),
}

/// Result of evaluating an expression that may fail to match (e.g. `capture` or `strip_prefix` miss).
pub(super) enum EvalOutcome<'a> {
    /// Expression produced a value.
    Value(EvalValue<'a>),
    /// Expression produced no value.
    Absent,
}

/// Post-order stack frame for iterative compound `CompiledCompareExpr` evaluation.
pub(super) enum EvalExprFrame<'e> {
    /// Evaluate `expr` and push its value onto the stack.
    Eval(&'e CompiledCompareExpr),
    /// Combine top `count` values into `EvalValue::Tuple`.
    MakeTuple(ArityCount),
    /// Concatenate top two `Str` values.
    Concat,
    /// Run precompiled regex capture on top `Str` value.
    Capture(&'e CompiledTextRegex),
    /// Lowercase top `Str` value.
    Lower,
    /// Strip prefix from top `Str` value.
    StripPrefix(CompareTextSlice<'e>),
    /// Strip suffix from top `Str` value.
    StripSuffix(CompareTextSlice<'e>),
    /// Count Unicode scalar values in top `Str` value.
    CharLen,
    /// Compute natural sort key of top `Str` value.
    NaturalKey,
    /// Checked addition of top two `Num` values.
    Add,
    /// Checked subtraction of top two `Num` values.
    Subtract,
}

/// Reusable scratch buffers allowing iterative compound expression evaluation without per-item allocation.
pub(super) struct EvalScratch<'e, 'a> {
    /// Traversal work stack.
    pub(super) work: Vec<EvalExprFrame<'e>>,
    /// Post-order evaluated value stack.
    pub(super) vals: EvalValStack<'a>,
}

/// Total ordering result between two `EvalValue`s.
pub(super) enum EvalOrder {
    /// Compatible values with lexicographic/scalar ordering.
    Ordered(Ordering),
    /// Incompatible types or mismatched tuple arities.
    Incomparable,
}

/// Directed edge between two dense interned vertex IDs.
#[derive(Clone, Copy)]
pub(super) struct DirectedEdge {
    /// Source vertex index.
    pub(super) src: NodeId,
    /// Destination vertex index.
    pub(super) dst: NodeId,
}

/// Explicit DFS stack frame for non-recursive Tarjan SCC traversal.
pub(super) struct TarjanFrame {
    /// Current vertex index.
    pub(super) node: NodeId,
    /// Next outgoing edge offset inside `adj[node]`.
    pub(super) edge_pos: EdgePos,
}

/// Unified single-loop Tarjan step eliminating nested worklist loops.
pub(super) enum TarjanStep {
    /// Advance DFS on the top frame of `frames`.
    Dfs,
    /// Pop one vertex from `tarjan_stack` belonging to the completed SCC rooted at `root`.
    PopScc {
        /// SCC root vertex where `low == disc`.
        root: NodeId,
        /// Lowlink timestamp propagated to parent after popping completes.
        fin_low: DiscoveryTime,
        /// Assigned SCC identifier.
        scc_id: SccId,
        /// Running member count for `scc_id`.
        members: SccSize,
    },
}

/// Directed adjacency list interned from a `RelationSet`.
pub(super) struct DirectedGraph {
    /// Interned vertex key -> dense vertex index `0..adj.len()`.
    pub(super) node_ids: FxHashMap<KeyCell, NodeId>,
    /// Outgoing adjacency list per dense vertex index.
    pub(super) adj: Vec<Vec<NodeId>>,
    /// Direct self-loop flag per dense vertex index.
    pub(super) self_loops: Vec<Flag>,
}

/// Mutable state for single-loop iterative Tarjan SCC computation.
pub(super) struct TarjanState {
    /// One-based discovery timestamps (`0` means unvisited).
    pub(super) disc: Vec<DiscoveryTime>,
    /// Lowest reachable discovery timestamp per vertex.
    pub(super) low: Vec<DiscoveryTime>,
    /// Whether each vertex is currently on `tarjan_stack`.
    pub(super) on_stack: Vec<Flag>,
    /// Assigned SCC identifier per vertex.
    pub(super) scc_id: Vec<SccId>,
    /// Vertex count per SCC identifier.
    pub(super) scc_sizes: Vec<SccSize>,
    /// Active SCC candidate stack.
    pub(super) tarjan_stack: Vec<NodeId>,
    /// Explicit call-frame stack replacing recursion.
    pub(super) frames: Vec<TarjanFrame>,
    /// Monotonic discovery counter.
    pub(super) next_disc: DiscoveryTime,
    /// Next candidate root vertex index for outer component sweep.
    pub(super) next_root: NodeId,
}

/// Next `TarjanStep` produced by advancing one DFS edge or finalizing one DFS frame.
pub(super) enum NextTarjanDfs {
    /// Continue loop with updated `TarjanStep`.
    Continue(TarjanStep),
    /// All vertices visited and finalized.
    Done,
}

/// Precomputed strongly-connected-component index supporting O(1) `cyclic(from, to)` probes.
pub(super) struct SccIndex {
    /// Interned vertex key -> dense vertex index `0..node_count`.
    pub(super) node_ids: FxHashMap<KeyCell, NodeId>,
    /// Strongly-connected-component ID per dense vertex index.
    pub(super) scc_id: Box<[SccId]>,
    /// Number of vertices belonging to each SCC ID.
    pub(super) scc_sizes: Box<[SccSize]>,
    /// Whether each vertex has a direct self-loop edge `(v, v)`.
    pub(super) self_loops: Box<[Flag]>,
}

/// Composite lookup key for cached Tarjan SCC indexes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct SccCacheKey {
    /// Edge relation identifier.
    pub(super) edge_relation: RelationId,
    /// Source vertex column offset.
    pub(super) src_column: ColumnIndex,
    /// Destination vertex column offset.
    pub(super) dst_column: ColumnIndex,
}

/// Precomputed reachability count index supporting O(1) distinct reachable destination count probes.
pub(super) struct ReachabilityIndex {
    /// Interned vertex key -> dense vertex index `0..reach_counts.len()`.
    pub(super) node_ids: FxHashMap<KeyCell, NodeId>,
    /// Distinct reachable destination vertex count per dense vertex index.
    pub(super) reach_counts: Box<[ScalarInt]>,
}

/// Monotonic BFS visitation epoch stamp distinguishing source sweeps without clearing the array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VisitStamp(pub(super) u32);

/// Reusable single-loop BFS scratch buffers for precomputing distinct reachability counts.
pub(super) struct ReachScratch {
    /// Per-vertex visitation stamp (`stamp` marks visited in the current source sweep).
    pub(super) visited: Vec<VisitStamp>,
    /// Reusable BFS queue.
    pub(super) queue: Vec<NodeId>,
    /// Monotonic visitation stamp incremented once per source vertex.
    pub(super) stamp: VisitStamp,
}

/// Validated relation-ID lookup registry and upfront SCC/reachability index store for one execution run.
pub(super) struct ExecCtx<'a> {
    /// Dense validated relation tables aligned 1:1 with `EvalProgram::relations`.
    pub(super) tables: Box<[&'a RelationSet]>,
    /// Prebuilt SCC indexes keyed by `(edge_relation, src_col, dst_col)`.
    pub(super) scc_cache: BTreeMap<SccCacheKey, SccIndex>,
    /// Prebuilt distinct reachability count indexes keyed by `(edge_relation, src_col, dst_col)`.
    pub(super) reach_cache: BTreeMap<SccCacheKey, ReachabilityIndex>,
}

/// Explicit per-clause runtime complexity guard preventing degenerate quadratic bucket blowups.
#[derive(Clone, Debug)]
pub(super) struct JoinBudget {
    /// Total O(1) key-only probes (semi-join `KeySet` / `DirectCounts`) performed in this clause.
    pub(super) key_probes: ProbeCount,
    /// Total multi-row bucket candidate probe evaluations consumed so far in this clause.
    pub(super) bucket_probes: ProbeCount,
    /// Maximum permitted multi-row bucket candidate probe evaluations.
    pub(super) max_probes: ProbeCount,
    /// Maximum permitted bucket probes attributable to any single repeated join key.
    pub(super) max_key_bucket_probes: ProbeCount,
    /// Maximum permitted intermediate row tuples materialized by a join step.
    pub(super) max_intermediate_rows: ProbeCount,
    /// Cumulative multi-row bucket probes tracked per `(SubqueryId, bucket_id)`.
    pub(super) subquery_key_probes: Vec<Vec<ProbeCount>>,
}

/// Deduplicated bucket row candidate pairing representative row index with multiplicity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BucketRowEntry {
    /// Representative row offset inside the inner `RelationSet`.
    pub(super) row_index: RowIndex,
    /// Number of identical inner rows collapsed into this entry.
    pub(super) multiplicity: ScalarInt,
}

/// Prebuilt runtime index for one `CompiledAntijoin`.
pub(super) enum BuiltAntijoin<'a> {
    /// Uncorrelated existential check evaluated once in O(M).
    Uncorrelated {
        /// Whether at least one inner row passed `inner_local_filters`.
        any_row: Flag,
    },
    /// Hash set when no residual correlated predicate exists (O(1) probe).
    KeySet {
        /// Distinct keys present in the filtered inner relation.
        keys: FxHashSet<JoinKey>,
    },
    /// Hash bucket table when residual correlated predicates must be checked per matching key.
    Buckets {
        /// Inner relation table.
        table: &'a RelationSet,
        /// Composite join key -> dense bucket ID indexing `bucket_rows`.
        key_to_bucket: FxHashMap<JoinKey, BucketId>,
        /// Deduplicated matching row indices per bucket ID.
        bucket_rows: Vec<Vec<RowIndex>>,
    },
}

/// Prebuilt runtime index for one `CompiledGroupCount`.
pub(super) enum BuiltGroupCount<'a> {
    /// Uncorrelated global count computed once in O(M).
    Uncorrelated {
        /// Global count of matching rows (or distinct values).
        count: ScalarInt,
    },
    /// Direct hash map `JoinKey -> count` when no residual correlated predicate exists.
    DirectCounts {
        /// Pre-aggregated count per composite join key.
        counts: FxHashMap<JoinKey, ScalarInt>,
    },
    /// Hash bucket table when residual correlated predicates must be checked per matching key.
    Buckets {
        /// Inner relation table.
        table: &'a RelationSet,
        /// Composite join key -> dense bucket ID indexing `bucket_rows`.
        key_to_bucket: FxHashMap<JoinKey, BucketId>,
        /// Deduplicated `(representative_row_idx, multiplicity)` entries per bucket ID.
        bucket_rows: Vec<Vec<BucketRowEntry>>,
    },
}

/// One prebuilt hoisted subquery index (built ONCE per clause execution).
pub(super) enum BuiltSubquery<'a> {
    /// Prebuilt antijoin / semijoin index.
    Antijoin(BuiltAntijoin<'a>),
    /// Prebuilt group-count index.
    GroupCount(BuiltGroupCount<'a>),
}

/// Immutable read-only view over prebuilt SCC and subquery indexes for predicate evaluation.
pub(super) struct ClauseIndexes<'a, 'b> {
    /// Validated relation tables and prebuilt SCC cache.
    pub(super) ctx: &'b ExecCtx<'a>,
    /// Compiled subquery specs aligned with `subqueries`.
    pub(super) subquery_specs: &'b [CompiledSubquery],
    /// Upfront prebuilt subquery indexes aligned with `subquery_specs`.
    pub(super) subqueries: &'b [BuiltSubquery<'a>],
    /// Compiled cycle specs aligned with `CompiledCompareClause::cycles`.
    pub(super) cycles: &'b [CompiledCycleSpec],
}

/// Phase of one bucketed antijoin/semijoin candidate scan frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AntijoinCheckPhase {
    /// Advance directly to the next candidate row.
    NextCandidate,
    /// Inspect `verdict` produced by the previous candidate's residual check before advancing.
    AwaitingResidual,
}

/// Pending candidate multiplicity awaiting completion of a residual check.
#[derive(Clone, Copy)]
pub(super) enum PendingMultiplicity {
    /// No residual check is currently pending.
    Empty,
    /// Residual check is pending for a candidate entry with this multiplicity.
    Ready(ScalarInt),
}

/// Pending candidate row awaiting completion of a distinct-column residual check.
#[derive(Clone, Copy)]
pub(super) enum PendingCandidateRow<'a> {
    /// No residual check is currently pending.
    Empty,
    /// Residual check is pending for this candidate row.
    Ready(&'a EvalRow),
}

/// Active candidate scan state for a bucketed antijoin/semijoin subquery frame.
pub(super) struct AntijoinBucketFrame<'a, 'p> {
    /// Owning hoisted subquery identifier.
    pub(super) id: SubqueryId,
    /// Compiled antijoin specification.
    pub(super) spec: &'p CompiledAntijoin,
    /// Inner relation table referenced by candidate row indices.
    pub(super) table: &'a RelationSet,
    /// Matched hash bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Candidate row offsets inside `table.rows`.
    pub(super) candidates: &'p [RowIndex],
    /// Next candidate offset to probe.
    pub(super) pos: CursorPos,
    /// Whether `verdict` holds the residual result of the previous candidate.
    pub(super) phase: AntijoinCheckPhase,
}

/// Active candidate scan state for a bucketed `CompareDistinct::AllRows` group-count frame.
pub(super) struct GroupCountAllFrame<'a, 'p> {
    /// Owning hoisted subquery identifier.
    pub(super) id: SubqueryId,
    /// Compiled group-count specification.
    pub(super) spec: &'p CompiledGroupCount,
    /// Inner relation table referenced by candidate row indices.
    pub(super) table: &'a RelationSet,
    /// Matched hash bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Deduplicated `(row_index, multiplicity)` candidates for the matched key.
    pub(super) candidates: &'p [BucketRowEntry],
    /// Next candidate offset to probe.
    pub(super) pos: CursorPos,
    /// Accumulated count of matching rows.
    pub(super) total: ScalarInt,
    /// Pre-evaluated right-hand-side threshold value.
    pub(super) rhs_num: ScalarInt,
    /// Multiplicity of the candidate whose residual is currently being evaluated.
    pub(super) pending_mult: PendingMultiplicity,
}

/// Active candidate scan state for a bucketed `CompareDistinct::Column` group-count frame.
pub(super) struct GroupCountDistinctFrame<'a, 'p> {
    /// Owning hoisted subquery identifier.
    pub(super) id: SubqueryId,
    /// Compiled group-count specification.
    pub(super) spec: &'p CompiledGroupCount,
    /// Inner relation table referenced by candidate row indices.
    pub(super) table: &'a RelationSet,
    /// Matched hash bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Deduplicated candidate entries for the matched key.
    pub(super) candidates: &'p [BucketRowEntry],
    /// Next candidate offset to probe.
    pub(super) pos: CursorPos,
    /// Column offset projected for distinctness.
    pub(super) col_idx: ColumnIndex,
    /// Set of distinct non-absent values observed so far.
    pub(super) seen: FxHashSet<KeyCell>,
    /// Pre-evaluated right-hand-side threshold value.
    pub(super) rhs_num: ScalarInt,
    /// Candidate row whose residual is currently being evaluated.
    pub(super) pending_row: PendingCandidateRow<'a>,
}

/// Explicit stack frame for unified non-recursive predicate and correlated-subquery evaluation.
pub(super) enum EvalPredFrame<'a, 'p> {
    /// Evaluate `pred` against active rows and write `verdict`.
    Eval(&'p CompiledComparePred),
    /// Short-circuit `And`: evaluate `rhs` only when `verdict == PredVerdict::Matched`.
    AndRhs(&'p CompiledComparePred),
    /// Short-circuit `Or`: evaluate `rhs` only when `verdict == PredVerdict::Rejected`.
    OrRhs(&'p CompiledComparePred),
    /// Conjunctive slice step: evaluate `preds[next_idx]` while `verdict == PredVerdict::Matched`.
    ConjSlice {
        /// Conjunctive predicate slice.
        preds: &'p [CompiledComparePred],
        /// Next predicate offset.
        next_idx: CursorPos,
    },
    /// Probe hoisted subquery `SubqueryId` against active rows.
    ProbeSubquery(SubqueryId),
    /// Advance one candidate in a bucketed antijoin/semijoin subquery.
    AntijoinBuckets(AntijoinBucketFrame<'a, 'p>),
    /// Advance one candidate in a bucketed `AllRows` group-count subquery.
    GroupCountAllBuckets(GroupCountAllFrame<'a, 'p>),
    /// Advance one candidate in a bucketed `Column` distinct group-count subquery.
    GroupCountDistinctBuckets(GroupCountDistinctFrame<'a, 'p>),
}

/// Boolean evaluation verdict held by `EvalPredState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PredVerdict {
    /// Predicate evaluated to true.
    Matched,
    /// Predicate evaluated to false.
    Rejected,
}

/// Co-mutated state for unified single-loop predicate and subquery evaluation.
pub(super) struct EvalPredState<'a, 'b, 'r, 'p> {
    /// Base row binding slice when `slot_stack` is empty.
    pub(super) base_rows: &'r [BoundRow<'a>],
    /// Prebuilt immutable subquery and SCC indexes.
    pub(super) indexes: &'p ClauseIndexes<'a, 'p>,
    /// Per-clause runtime probe budget.
    pub(super) budget: &'b mut JoinBudget,
    /// Explicit evaluation continuation stack.
    pub(super) frames: Vec<EvalPredFrame<'a, 'p>>,
    /// LIFO stack of merged row-binding frames for active bucketed subqueries.
    pub(super) slot_stack: Vec<Vec<BoundRow<'a>>>,
    /// Most recent boolean evaluation result.
    pub(super) verdict: PredVerdict,
}

/// Deduplication key pairing a hash bucket ID with a right-hand row reference.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct JoinBucketRowKey<'a> {
    /// Hash bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Right-hand relation row reference.
    pub(super) row: &'a EvalRow,
}

/// Matched right-hand row awaiting flat scattering into its hash bucket.
#[derive(Clone, Copy)]
pub(super) struct MatchedJoinRow<'a> {
    /// Target bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Borrowed right-hand row.
    pub(super) row: &'a EvalRow,
}

/// Deduplicated flat hash-bucket index built over a join step's right-hand relation.
pub(super) struct JoinHashBuckets<'a> {
    /// Composite join key -> dense bucket ID indexing `buckets`.
    pub(super) key_to_bucket: FxHashMap<JoinKey, BucketId>,
    /// Deduplicated matching right-hand rows per bucket ID.
    pub(super) buckets: Vec<Vec<&'a EvalRow>>,
    /// Raised when every bucket contains at most one deduplicated row (eligible for in-place 1-to-1 join).
    pub(super) all_singleton: Flag,
}

/// Mutable scratch buffers and budget counters threaded across join-bucket probes.
pub(super) struct JoinProbeBuffers<'a, 'b> {
    /// Immutable view over prebuilt clause indexes.
    pub(super) indexes: &'b ClauseIndexes<'a, 'b>,
    /// Query-level probe and fanout budget.
    pub(super) budget: &'b mut JoinBudget,
    /// Reusable probe-row buffer mutated in place for each candidate match.
    pub(super) probe_slots: Vec<BoundRow<'a>>,
    /// Accumulated per-key fanout probe counts for multi-row buckets.
    pub(super) per_key_probes: FxHashMap<JoinKey, ProbeCount>,
    /// Output surviving flattened tuple cells (`width` slots per row) for the current join step.
    pub(super) next_cells: Vec<BoundRow<'a>>,
}

/// Deduplication key pairing a subquery hash bucket ID with an inner row reference.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct BucketRowKey<'a> {
    /// Hash bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Inner relation row reference.
    pub(super) row: &'a EvalRow,
}

/// Deduplication key pairing a hash bucket ID with a distinct cell value.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct DistinctBucketCell {
    /// Hash bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Distinct cell value within the bucket.
    pub(super) cell: KeyCell,
}

/// Matched inner row awaiting scattering into its subquery bucket vector.
#[derive(Clone, Copy)]
pub(super) struct MatchedBucketRow {
    /// Target bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Inner row offset.
    pub(super) row_index: RowIndex,
}

/// Matched inner row multiplicity entry awaiting scattering into its bucket vector.
#[derive(Clone, Copy)]
pub(super) struct MatchedBucketCount {
    /// Target bucket identifier.
    pub(super) bucket_id: BucketId,
    /// Inner row offset.
    pub(super) row_index: RowIndex,
    /// Collapsed row multiplicity.
    pub(super) multiplicity: ScalarInt,
}

/// Co-mutated program execution state shared across clauses in one execution run.
pub(super) struct ProgramExecState<'a> {
    /// Validated relation tables and upfront SCC index cache.
    pub(super) ctx: ExecCtx<'a>,
    /// Accumulated emitted hits across all clauses.
    pub(super) hits: Vec<EvalHit>,
    /// Total upfront hoisted subquery index builds across all clauses.
    pub(super) subquery_builds: ProbeCount,
    /// Total O(1) key-only probes recorded across all clauses.
    #[cfg(test)]
    pub(super) key_probes: ProbeCount,
    /// Total multi-row bucket candidate probes recorded across all clauses.
    #[cfg(test)]
    pub(super) bucket_probes: ProbeCount,
}

/// Test-only execution outcome pairing emitted hits with execution complexity statistics.
#[cfg(test)]
#[derive(Debug)]
pub struct ExecutedProgramWithStats {
    /// Deterministically sorted and deduplicated hits.
    pub(crate) hits: Vec<EvalHit>,
    /// Total number of hoisted subquery indexes constructed during execution.
    pub(crate) subquery_builds: ProbeCount,
    /// Total O(1) key-only probes (deduplicated semi-joins, `KeySet`, `DirectCounts`).
    pub(crate) key_probes: ProbeCount,
    /// Total multi-row bucket candidate probes (filtered semi-joins, inner joins, residual buckets).
    pub(crate) bucket_probes: ProbeCount,
}
