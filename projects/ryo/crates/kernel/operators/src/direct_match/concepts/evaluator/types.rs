//! Operational work-data structures owned by `evaluator` service operations.

use super::constants::INLINE_VALUES_CAP;
use super::schema::{
    AuditRequest, AuditSpanHit, BindingSlotPos, CompiledStreamBranch, CompiledStreamCond,
    ContainEntry, DirCodeKey, DirectFactEntry, DirectiveCommentCursor, DirectiveMarks, EvalFrame,
    EvalInt, EvalReject, EvalSpanKey, ExcludedKey, GovernedHit, GroupSeq, GroupWinTask,
    HitBufferLen, HitKey, InlineStackLen, LineCursor, MarkedRange, MinSegment, OpEntry,
    PendingStreamSlot, PublishedHit, RuleDirectiveTarget, Scalar, SegmentIndex, SeriesOrderKey,
    SharedBytes, SliceRange, StartMinEntry, TaggedContainEntry, TaggedInterval, TargetLineKey,
    TargetOrdinal, WinKey, WindowValue,
};
use crate::compare::schema::{CompiledExtractSpec, EvalCell};
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, CompiledPolicy, DirectiveGroups, PartitionKey, SlotAncCount,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, CompiledRegex, SourceBytes};
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use crate::direct_match::schema::{BoundSlot, CompiledCondition, DirectHit, FileContext};
use compact_str::CompactString;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, ScopedDirectiveList};
use ryo_language::{ByteSpan, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{BoundPathQuery, MatchValue, PolicyScope, Series};
use ryo_relations::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Typed reusable owned byte scratch buffer for scalar transforms.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EvalByteBuf(pub(super) Vec<u8>);

/// Transparent two-word 128-bit ASCII byte bitmask.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EvalAsciiMaskPair(pub(super) [u64; 2]);

/// Accumulated evaluation output for one file.
pub(super) struct OutState<N> {
    /// Unconditionally published findings awaiting deduplication.
    pub(super) published: Vec<PublishedHit<N>>,
    /// Comment-governed findings awaiting directive filtering.
    pub(super) governed: Vec<GovernedHit<N>>,
    /// Unused-directive audit requests recorded for this file.
    pub(super) audits: Vec<AuditRequest>,
    /// Excluded `(HitKey, EvalSpanKey)` entries.
    pub(super) excluded: FxHashSet<ExcludedKey>,
    /// Earliest observed span per `HitKey` for `MatchExtent::First`.
    pub(super) earliest: FxHashMap<HitKey, EvalSpanKey>,
    /// Lazily populated per-file scoped attribute directives.
    pub(super) scoped_directives: ScopedDirectiveList,
    /// Raised once `scoped_directives` has been loaded from `tree.scoped_directives`.
    pub(super) scoped_directives_loaded: Flag,
}

/// Shared owned scalar value for precomputed group-window and file-stream slots.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum WinScalar {
    /// Signed 64-bit integer scalar.
    Number(EvalInt),
    /// Shared immutable byte sequence (O(1) refcount share across streamed rows).
    Bytes(SharedBytes),
}

/// Borrowed view over either zero-`Rc` inline simple-clause facts or `Rc`-shared expanded-row facts.
#[derive(Clone, Copy)]
pub(super) enum FactView<'a> {
    /// Inline per-hit facts owned by `RowWorkBufs::direct_facts` (zero heap allocation per fact).
    Direct(&'a [DirectFactEntry]),
    /// Shared facts owned by expanded `FactRow::facts`.
    Shared(&'a [FactEntry]),
}

/// Materialized semantic fact for one `(slot, property)` pair.
pub(super) struct FactEntry {
    /// Capture slot index.
    pub(super) slot: Count,
    /// Materialized syntax property.
    pub(super) prop: SyntaxProperty,
    /// Shared materialized property value (O(1) refcount share across expanded rows).
    pub(super) val: Rc<SyntaxValue>,
}

/// One surviving structural hit together with its materialized facts.
pub(super) struct FactRow<N> {
    /// Captured slot bindings for the hit.
    pub(super) bindings: Vec<BoundSlot<N>>,
    /// Lazy syntax facts materialized for this row.
    pub(super) facts: Vec<FactEntry>,
    /// Shared precomputed `ancestor_count` results per slot (O(1) per query and row expansion).
    pub(super) anc_counts: Rc<[SlotAncCount]>,
}

/// Borrowed context for evaluating a scalar `where` condition.
pub(super) struct EvalCtx<'a, N> {
    /// Bound capture slots for the candidate row.
    pub(super) bindings: &'a [BoundSlot<N>],
    /// Raw file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Byte offsets of physical line starts when needed.
    pub(super) line_starts: &'a [Count],
    /// Materialized lazy facts for the candidate row.
    pub(super) facts: FactView<'a>,
    /// Materialized operator token spans for the candidate row.
    pub(super) ops: &'a [OpEntry],
    /// Precomputed `ancestor_count` results per slot.
    pub(super) anc_counts: &'a [SlotAncCount],
    /// Clause-level deduplicated `ancestor_count(slot, kinds)` query descriptors.
    pub(super) anc_count_queries: &'a [AncCountQuery],
    /// Precomputed `ChildCount` results in expression traversal order.
    pub(super) child_counts: &'a [EvalInt],
    /// Precomputed classic integer window aggregate for the condition.
    pub(super) window: Result<EvalInt, EvalReject>,
}

/// Projection required by a deferred sink. Extraction always needs the full row.
pub(super) enum DeferredOutput<N> {
    /// Expanded or extracted row.
    Row(FactRow<N>),
    /// A single observable binding, with its original identity.
    Anchor(BoundSlot<N>),
}

/// One surviving deferred output tagged with its owning clause ordinal.
pub(super) struct ReadyDeferredRow<N> {
    /// Clause ordinal that produced this row.
    pub(super) clause: ClauseId,
    /// Surviving deferred row or anchor.
    pub(super) output: DeferredOutput<N>,
}

/// One repeated-fact occurrence tagged with its owning clause ordinal for batch sorting.
pub(super) struct RepeatedEntry<N> {
    /// Clause ordinal that produced this repeat.
    pub(super) clause: ClauseId,
    /// Ordered occurrence payload.
    pub(super) occurrence: Occurrence<N>,
}

/// A sole prior-count test partitions on its fact and discards just the
/// first occurrence in file order. Other windows require the ordered rows.
pub(super) enum FilePartition<N> {
    /// Expressions consuming complete rows.
    Ordered(Vec<FactRow<N>>),
    /// First occurrence by key and all confirmed repeats.
    Repeated(RepeatedFacts<N>),
}

/// Stable file order includes the arrival ordinal for tied spans.
pub(super) struct Occurrence<N> {
    /// The only binding needed after the window.
    pub(super) anchor: BoundSlot<N>,
    /// Order across all input chunks for the clause.
    pub(super) seq: Count,
}

/// The earliest anchor is withheld even when a later chunk reaches an
/// earlier source location. Repeats retain no facts, strings, or row vectors.
pub(super) struct RepeatedFacts<N> {
    /// One outstanding minimum per distinct value.
    pub(super) first: FxHashMap<PartitionKey, Occurrence<N>>,
    /// All rows that already have a predecessor.
    pub(super) kept: Vec<Occurrence<N>>,
}

/// Reusable per-file scratch buffers eliminating per-hit `Vec` allocations during condition evaluation.
pub(super) struct CondEvalScratch<'a> {
    /// Reusable post-order frame stack for arbitrary-depth compound expressions.
    pub(super) frames: Vec<EvalFrame<'a>>,
    /// Reusable byte buffer for LHS transforms (`Lower`, `NaturalKey`, `Concat`, `Tuple`).
    pub(super) lhs_bytes: EvalByteBuf,
    /// Reusable byte buffer for RHS transforms (`Lower`, `NaturalKey`, `Concat`, `Tuple`).
    pub(super) rhs_bytes: EvalByteBuf,
}

/// Inline stack-backed scalar value stack (zero heap alloc for `<= 8` live operands, zero `unsafe`).
pub(super) struct InlineValueStack<'a> {
    /// Fixed inline operand slots initialized with cheap numeric sentinels.
    pub(super) inline: [Scalar<'a>; INLINE_VALUES_CAP],
    /// Number of live elements in `inline` (`<= INLINE_VALUES_CAP`).
    pub(super) inline_len: InlineStackLen,
    /// Overflow operand storage used only when depth exceeds `INLINE_VALUES_CAP`.
    pub(super) overflow: Vec<Scalar<'a>>,
}

/// Post-order scalar value stack for reducing compound `MatchValue` frames.
pub(super) struct EvalValueStack<'a> {
    /// Compiled inline regexes referenced by `CountMatches`/`DistinctMatches`.
    pub(super) expr_regexes: &'a [CompiledRegex],
    /// Evaluated operand stack (inline for depth <= 8).
    pub(super) values: InlineValueStack<'a>,
}

/// Stateful scalar expression evaluator owning cursor offsets over regexes, windows, and child counts.
pub(super) struct ScalarEvaluator<'a, 'c, 'f, N> {
    /// Borrowed candidate row and file evaluation context.
    pub(super) ctx: &'c EvalCtx<'c, N>,
    /// Compiled inline regexes referenced by `CountMatches`/`DistinctMatches`.
    pub(super) expr_regexes: &'c [CompiledRegex],
    /// Current index into `expr_regexes`.
    pub(super) rx_idx: Count,
    /// Precomputed window aggregate values when evaluating a windowed condition.
    pub(super) win_vals: &'c [Result<WinScalar, EvalReject>],
    /// Current index into `win_vals`.
    pub(super) win_idx: Count,
    /// Current index into `EvalCtx::child_counts`.
    pub(super) cc_idx: Count,
    /// Reusable post-order frame stack for arbitrary-depth compound expressions.
    pub(super) frames: &'f mut Vec<EvalFrame<'a>>,
}

/// One buffered group-window row tagged with its grouping key and insertion sequence.
pub(super) struct GroupEntry<N> {
    /// Grouping key `(clause, anchor_id, anchor_span)`.
    pub(super) key: WinKey,
    /// Monotonic insertion sequence preserving original order within a group.
    pub(super) seq: GroupSeq,
    /// Surviving row payload.
    pub(super) row: FactRow<N>,
}

/// Flat deferred file-stream and group-window queues accumulated during one file evaluation pass.
pub(super) struct DeferredQueue<N> {
    /// Ordered by clause at insertion, including across chunk boundaries.
    pub(super) streams: BTreeMap<ClauseId, FilePartition<N>>,
    /// Flat buffer of group-window rows grouped by sorting on drain.
    pub(super) group_entries: Vec<GroupEntry<N>>,
}

/// Reusable collector for unused/duplicate directive spans across `AuditComments` clauses.
pub(super) struct AuditSpanCollector<'a> {
    /// Reusable set of self-rule names for the active `AuditComments` clause.
    pub(super) rule_set: FxHashSet<RuleDirectiveTarget<'a>>,
    /// Emitted unused/duplicate directive hits.
    pub(super) spans: Vec<AuditSpanHit>,
}

/// Mutable usage tracker over parsed directives during indexed hit matching.
pub(super) struct DirectiveUsageTracker<'a> {
    /// Parsed directives whose usage flags are marked as hits are suppressed.
    pub(super) parsed: Vec<AuditedDirective<'a>>,
}

/// Earliest winning directive index in `parsed` covering a finding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EarliestDir {
    /// No directive covers the finding.
    Absent,
    /// Smallest index in `parsed` covering the finding.
    At(Count),
}

/// Flat CSR table of disjoint sorted segment slices answering 1D point-min queries in O(log W).
pub(super) struct PointMinTable {
    /// Concatenated disjoint segments across all targets.
    pub(super) segments: Vec<MinSegment>,
    /// Per-target `[start, end)` slice bounds into `segments` (empty when no intervals exist).
    pub(super) ranges: Vec<SliceRange>,
}

/// Flat CSR storage of bottom-up min segment trees over `Overlap` range start offsets.
pub(super) struct StartMinTable {
    /// Concatenated sorted `start` offsets across all targets.
    pub(super) starts: Vec<Offset>,
    /// Concatenated iterative segment trees (`len == 2 * starts.len()`).
    pub(super) tree: Vec<Count>,
    /// Per-target `[start, end)` bounds into `starts` (tree slice is `[2*start .. 2*end)`).
    pub(super) ranges: Vec<SliceRange>,
}

/// Flat CSR storage of dominance-pruned `Contain` intervals per target.
pub(super) struct ContainTable {
    /// Concatenated non-dominated `Contain` intervals across all targets.
    pub(super) entries: Vec<ContainEntry>,
    /// Per-target `[start, end)` bounds into `entries`.
    pub(super) ranges: Vec<SliceRange>,
}

/// Flat accumulator collecting all directive targets and scopes in one pass before CSR finalization.
pub(super) struct DirectiveIndexBuilder<'a> {
    /// Mapping from target bytes to dense target ordinal.
    pub(super) target_ids: FxHashMap<RuleDirectiveTarget<'a>, TargetOrdinal>,
    /// Earliest file-scoped directive index per target ordinal.
    pub(super) first_file: Vec<EarliestDir>,
    /// Earliest inline line-scoped directive per `(target_id, line)`.
    pub(super) by_line: FxHashMap<TargetLineKey, Count>,
    /// Tagged wide multi-line intervals awaiting CSR sweep.
    pub(super) wide_raw: Vec<TaggedInterval>,
    /// Tagged scaled `Overlap` intervals awaiting CSR sweep.
    pub(super) overlap_raw: Vec<TaggedInterval>,
    /// Tagged `Overlap` start offsets awaiting CSR segment-tree build.
    pub(super) overlap_starts: Vec<StartMinEntry>,
    /// Tagged `Contain` intervals awaiting CSR dominance pruning.
    pub(super) contain_raw: Vec<TaggedContainEntry>,
    /// Direct O(1) lookup from `(dir_idx, code_name)` to code entry index.
    pub(super) code_slots: FxHashMap<DirCodeKey<'a>, Count>,
}

/// Per-file indexed directive lookup table preserving exact source-order priority.
pub(super) struct AuditDirectiveIndex<'a> {
    /// Dense ordinal per target (`RuleDirectiveTarget(&[])` for blanket, rule name bytes for named).
    pub(super) target_ids: FxHashMap<RuleDirectiveTarget<'a>, TargetOrdinal>,
    /// Earliest file-scoped directive per target ordinal.
    pub(super) first_file: Vec<EarliestDir>,
    /// Earliest inline line-scoped directive per `(target_id, line)`.
    pub(super) by_line: FxHashMap<TargetLineKey, Count>,
    /// Flat CSR table for wide multi-line scopes.
    pub(super) wide_lines: PointMinTable,
    /// Flat CSR table answering `Overlap` queries at `hit.start`.
    pub(super) overlap_point: PointMinTable,
    /// Flat CSR min segment trees answering `Overlap` queries for `hit.start < r.start < hit.end`.
    pub(super) overlap_starts: StartMinTable,
    /// Flat CSR dominance-pruned `Contain` intervals.
    pub(super) contain: ContainTable,
    /// Direct O(1) lookup from `(dir_idx, code_name)` to the entry index in `parsed[dir_idx].codes`.
    pub(super) code_slots: FxHashMap<DirCodeKey<'a>, Count>,
}

/// Stateful per-file comment directive parser owning open disable blocks and reusable scratch buffers.
pub(super) struct DirectiveParser<'src, 'ctx> {
    /// Compiled top-level directive regex.
    pub(super) dir_re: &'ctx CompiledByteRegex,
    /// Compiled individual rule-code entry regex.
    pub(super) entry_re: &'ctx CompiledByteRegex,
    /// Capture group indices for the active directive grammar.
    pub(super) groups: DirectiveGroups,
    /// Raw file source bytes.
    pub(super) src: SourceBytes<'src>,
    /// Physical line-start byte offsets.
    pub(super) starts: &'ctx [Count],
    /// Sorted comments for the file.
    pub(super) comments: &'ctx [RawComment],
    /// Exclusive end byte offset of the file.
    pub(super) end_off: Offset,
    /// Monotonic physical line cursor.
    pub(super) line: LineCursor,
    /// Open block-disable directives awaiting enable or dedent close.
    pub(super) open_stack: Vec<OpenDisable<'src>>,
    /// Emitted structured directives for the file.
    pub(super) out: Vec<AuditedDirective<'src>>,
    /// Reusable scratch buffer for parsing one directive's code list.
    pub(super) scratch_codes: Vec<DirectiveCode<'src>>,
    /// Reusable scratch set for deduplicating codes within one directive.
    pub(super) seen_codes: FxHashSet<RuleDirectiveTarget<'src>>,
    /// Reusable scratch buffer for matching `enable` target keys.
    pub(super) scratch_key: Vec<RuleDirectiveTarget<'src>>,
}

/// Mutable target-mark accumulator for fast non-auditing comment directive suppression.
pub(super) struct DirectiveMarkTable<'a> {
    /// Indexed marks keyed by blanket (`&[]`) or rule code bytes.
    pub(super) marks: FxHashMap<RuleDirectiveTarget<'a>, DirectiveMarks>,
    /// Exclusive end byte offset of the file.
    pub(super) end_off: Offset,
}

/// Monotonic bracket-depth scanner tracking comment cursor and open delimiter depth.
pub(super) struct BracketScanner<'a> {
    /// Raw file source bytes.
    pub(super) src: SourceBytes<'a>,
    /// Sorted comments for the file.
    pub(super) comments: &'a [RawComment],
    /// Monotonic index into `comments`.
    pub(super) comment_idx: DirectiveCommentCursor,
    /// Current unclosed `(` / `[` nesting depth.
    pub(super) depth: Count,
}

/// Borrowed projection context pairing bound slots with the precomputed physical line index.
pub(super) struct ExtentProjector<'a, N> {
    /// Bound capture slots for the candidate row.
    pub(super) bindings: &'a [BoundSlot<N>],
    /// Raw file source bytes.
    pub(super) src: SourceBytes<'a>,
    /// Precomputed physical line-start byte offsets (populated when `extent_needs_lines` is raised).
    pub(super) line_starts: &'a [Count],
}

/// Candidate surviving extraction row coupled with its projected hit metadata.
pub(super) struct AcceptedExtractRow<N> {
    /// Clause ordinal that produced this row.
    pub(super) clause: ClauseId,
    /// Projected finding span/identity for exclusion and earliest-span filtering.
    pub(super) published: PublishedHit<N>,
    /// Fully evaluated `FactRow` carrying bindings, materialized facts, and ancestor kinds.
    pub(super) row: FactRow<N>,
}

/// Accumulated extraction state mirroring ordinary `OutState` policy, exclusion, and directive tracking.
pub(super) struct ExtractOutState<N> {
    /// Unconditionally or policy-approved surviving rows awaiting exclusion/earliest filtering.
    pub(super) accepted: Vec<AcceptedExtractRow<N>>,
    /// Comment-governed surviving rows awaiting directive suppression filtering.
    pub(super) governed_hits: Vec<GovernedHit<N>>,
    /// Parallel `FactRow`s aligned 1:1 with `governed_hits`.
    pub(super) governed_rows: Vec<FactRow<N>>,
    /// Comment-directive audit clauses awaiting unused/duplicate directive evaluation.
    pub(super) audits: Vec<AcceptedExtractRow<N>>,
    /// Excluded `(HitKey, EvalSpanKey)` entries recorded by `Exclude`/`ExcludeSpan` clauses.
    pub(super) excluded: FxHashSet<ExcludedKey>,
    /// Earliest observed span per `HitKey` for `MatchExtent::First`.
    pub(super) earliest: FxHashMap<HitKey, EvalSpanKey>,
    /// Lazily populated per-file scoped attribute directives.
    pub(super) scoped_directives: ScopedDirectiveList,
    /// Raised once `scoped_directives` has been loaded from `tree.scoped_directives`.
    pub(super) scoped_directives_loaded: Flag,
}

/// Decision returned when scoped attribute suppression must be checked for an extraction row.
pub(super) enum ExtractRecordAction<'a, N> {
    /// Row was already recorded, deferred to comment directives, excluded, or skipped.
    Done,
    /// Row requires scoped attribute directive evaluation before acceptance.
    CheckSuppress {
        /// Policy carrying pre-split target diagnostic names.
        policy: &'a CompiledPolicy,
        /// Scope anchor (`Finding` or enclosing `Binding(slot)`).
        owner: PolicyScope,
        /// Candidate accepted row awaiting approval.
        cand: AcceptedExtractRow<N>,
    },
}

/// Outcome of advancing one condition row before flow-path queries.
pub(super) enum RowStep<'c, N> {
    /// Row satisfied the condition (or deferred to a window pass) and remains active.
    Keep(FactRow<N>),
    /// Row requires a control-flow reachability query before continuing.
    PathQuery {
        /// Active row awaiting flow-path witness expansion.
        row: FactRow<N>,
        /// Capture slot receiving the witness span.
        slot: Count,
        /// Property key recorded in `row.facts`.
        property: SyntaxProperty,
        /// Syntax node anchoring the flow region.
        entry_node: N,
        /// Shared materialized entry fact value.
        val: Rc<SyntaxValue>,
        /// Owner byte span of the bound slot.
        span: ByteSpan,
        /// Path reachability query to evaluate.
        query: &'c BoundPathQuery,
    },
    /// Row failed the condition or expanded into `work` and needs no further handling here.
    Done,
}

/// Reusable per-file evaluation state bundling row scratch buffers, line index, and expression scratch.
pub(super) struct RowWorkBufs<'a, N> {
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Raw file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// Lazily populated physical line-start byte offsets.
    pub(super) line_starts: Vec<Count>,
    /// Active rows surviving the current condition step.
    pub(super) rows: Vec<FactRow<N>>,
    /// Next-step staging buffer swapped with `rows`.
    pub(super) next: Vec<FactRow<N>>,
    /// Stack of rows expanded by collection properties during one condition step.
    pub(super) work: Vec<FactRow<N>>,
    /// Reusable per-row materialized facts buffer for expanded `or`-group evaluation.
    pub(super) facts: Vec<FactEntry>,
    /// Reusable zero-`Rc` inline facts buffer for simple clauses (zero heap `Rc` allocations per hit).
    pub(super) direct_facts: Vec<DirectFactEntry>,
    /// Shared empty `anc_counts` slice eliminating per-hit `Rc::from(vec![])` allocations.
    pub(super) empty_anc_counts: Rc<[SlotAncCount]>,
    /// Reusable operator-span and child-count evaluation scratch buffers.
    pub(super) eval: StreamEvalScratch<'a, N>,
}

/// Reusable item-text renderer and row expander sharing immutable `Rc` buffers across expanded rows.
pub(super) struct CollectionExpander<'a, N> {
    /// Source row being expanded.
    pub(super) row: &'a FactRow<N>,
    /// Precomputed slot index in `row.bindings`.
    pub(super) slot_pos: BindingSlotPos,
    /// Target capture slot receiving the expanded item.
    pub(super) slot: Count,
    /// Collection syntax property being expanded.
    pub(super) property: SyntaxProperty,
    /// Parent binding providing base span for relative collection items.
    pub(super) parent_binding: BoundSlot<N>,
    /// Reusable formatting buffer for `PatternCharacter` keys.
    pub(super) text_buf: CompactString,
}

/// Precomputed group-window values for one condition in a window group.
pub(super) enum GroupWinResult<'a> {
    /// Classic single integer window aggregate.
    Int(WindowValue<'a>),
    /// General sequence of evaluated scalar window aggregates.
    Scalars {
        /// Condition owning these precomputed window values.
        cond: &'a CompiledCondition,
        /// Evaluated window values in traversal order.
        values: Box<[Result<WinScalar, EvalReject>]>,
    },
}

/// Per-slot state maintained while streaming file-ordered rows through a file-stream operator.
pub(super) enum StreamSlotState<'a> {
    /// Value of the inner expression evaluated on the first row in file order.
    First {
        /// Cached first-row scalar result.
        value: Result<WinScalar, EvalReject>,
    },
    /// Rolling previous-row value for `PrevInFile`.
    Prev {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
        /// Value observed on the previous row.
        prev: Result<WinScalar, EvalReject>,
    },
    /// Running count of prior occurrences per key for `PriorCountInFile`.
    PriorCount {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
    },
    /// Precomputed total occurrences per key across the file for `CountInFile`.
    TotalCount {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
    },
}

/// Flat reusable value stack for iterative post-order `Series` evaluation with zero per-step allocations.
pub(super) struct SeriesEvalStack {
    /// Concatenated stack of `row_len`-sized value slices.
    pub(super) buf: Vec<EvalInt>,
    /// Reusable ordered `(key, idx)` tree for `PriorMax` sweeps without per-step sorting.
    pub(super) ordered: BTreeSet<SeriesOrderKey>,
}

/// Reusable scratch buffers shared across row-level stream and group-window evaluations.
pub(super) struct StreamEvalScratch<'a, N> {
    /// Materialized operator token spans for the active expression.
    pub(super) ops: Vec<OpEntry>,
    /// Unique capture slots needing `MatchProperty::Op` resolution.
    pub(super) op_slots: Vec<Count>,
    /// Precomputed `ChildCount` values in expression traversal order.
    pub(super) child_counts: Vec<EvalInt>,
    /// Reusable AST child list buffer for `tree.children(...)`.
    pub(super) children: NodeList<N>,
    /// Reusable AST worklist stack for iterative `ChildCount` collection.
    pub(super) expr_stack: Vec<&'a MatchValue>,
    /// Reusable kind filter set for O(1) `ChildCount` matching.
    pub(super) kind_set: FxHashSet<KindBits>,
    /// Reusable set for `DistinctCount(Series::Value(..))` aggregation.
    pub(super) distinct_keys: FxHashSet<WinScalar>,
    /// Reusable staging buffer for one condition's evaluated scalar window aggregates.
    pub(super) win_values: Vec<Result<WinScalar, EvalReject>>,
    /// Reusable scalar condition-evaluation frame and byte scratch buffers.
    pub(super) cond_scratch: CondEvalScratch<'a>,
}

/// Pure AST worklist collecting group-window tasks from both sides of a condition.
pub(super) struct GroupWinTaskCollector<'a> {
    /// Accumulated tasks in exact expression traversal order.
    pub(super) tasks: Vec<GroupWinTask<'a>>,
    /// Running inline regex cursor.
    pub(super) rx_cursor: Count,
    /// Reusable AST traversal stack.
    pub(super) stack: Vec<&'a MatchValue>,
}

/// Composite map key `(slot_idx, key)` for stream occurrence counts.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct StreamSlotKey {
    /// Stream slot ordinal.
    pub(super) slot_idx: Count,
    /// Evaluated scalar key.
    pub(super) key: WinScalar,
}

/// Flat CSR representation of registered file-stream slot state machines and condition ranges.
pub(super) struct CompiledStreamSlots<'a> {
    /// Ordered slot state machines stepped once per row.
    pub(super) slots: Vec<StreamSlotState<'a>>,
    /// Shared prior-occurrence map keyed by `(slot_idx, key)` for all `PriorCountInFile` slots.
    pub(super) prior_seen: FxHashMap<StreamSlotKey, EvalInt>,
    /// Shared total-occurrence map keyed by `(slot_idx, key)` for all `CountInFile` slots.
    pub(super) total_counts: FxHashMap<StreamSlotKey, EvalInt>,
    /// Flat list of all stream conditions (top-level followed by `or`-group branch conditions).
    pub(super) conds: Vec<CompiledStreamCond<'a>>,
    /// Exclusive end index of top-level stream conditions inside `conds`.
    pub(super) top_cond_end: SegmentIndex,
    /// Flat list of `or`-group branches in ascending `group_id` order.
    pub(super) branches: Vec<CompiledStreamBranch>,
    /// Number of active stream `or` groups.
    pub(super) group_count: Count,
    /// Reusable per-row evaluated slot values avoiding per-row heap allocations.
    pub(super) row_vals: Vec<Result<WinScalar, EvalReject>>,
}

/// Bundled builder pairing `CompiledStreamSlots` with its reusable AST/pending scratch.
pub(super) struct StreamSlotBuilder<'a> {
    /// Compiled stream slot state machines and conditions under construction.
    pub(super) compiled: CompiledStreamSlots<'a>,
    /// Reusable AST traversal stack and pending slot specs.
    pub(super) scratch: StreamSlotCompileScratch<'a>,
}

/// Fact row paired with its original index for stable preorder sorting.
pub(super) struct IndexedFactRow<N> {
    /// Original arrival index.
    pub(super) idx: Count,
    /// Fact row payload.
    pub(super) row: FactRow<N>,
}

/// Reusable AST and pending-slot buffers for compiling file-stream slots.
pub(super) struct StreamSlotCompileScratch<'a> {
    /// Reusable AST traversal stack for pure slot collection.
    pub(super) ast_stack: Vec<&'a MatchValue>,
    /// Reusable pending slot buffer for one condition.
    pub(super) pending: Vec<PendingStreamSlot<'a>>,
}

/// Passive state payload for `EvaluatorStreamService` in Phase-1 evaluation mode.
pub(super) struct EvalStreamState<'s, N> {
    /// Raised when any clause in `program` uses `CompiledPolicy::AuditComments`.
    pub(super) has_audit_clauses: Flag,
    /// Raised when `program` has Phase-2 exclusion deltas.
    pub(super) has_exclude_deltas: Flag,
    /// Raised once any non-empty structural hit chunk has been processed.
    pub(super) saw_any_hits: Flag,
    /// Raised when an `AuditComments` clause hit was observed across pushed chunks.
    pub(super) saw_audit_hit: Flag,
    /// Distinct rule ordinals that emitted structural hits (populated only for audit+exclude packs).
    pub(super) seen_rules: Vec<Flag>,
    /// Accumulated evaluation output across all pushed chunks.
    pub(super) out: OutState<N>,
    /// Leading prefix length of `out.published` already partitioned as non-streamable.
    pub(super) buffered_prefix_len: HitBufferLen,
    /// Reusable staging buffer used only when flushing `>= DIRECT_HIT_FLUSH_THRESHOLD` streamable hits.
    pub(super) streamable: Vec<PublishedHit<N>>,
    /// Reusable bounded flush buffer projecting deduplicated `streamable` hits into `DirectHit`s.
    pub(super) flush_buf: Vec<DirectHit>,
    /// Per-rule count of hits already flushed to the streaming sink.
    pub(super) streamed_counts: Vec<Count>,
    /// Deferred file-stream and group-window rows accumulated across all pushed chunks.
    pub(super) deferred: DeferredQueue<N>,
    /// Lazy per-file comment directive filter for non-audit streaming chunks.
    pub(super) directive_filter: LazyDirectiveFilter<'s>,
    /// Watermark length on `out.published` for periodic in-place deduplication.
    pub(super) next_compact_at: HitBufferLen,
}

/// Passive state payload for `EvaluatorStreamService` in Stage-1 extraction mode.
pub(super) struct ExtractStreamState<'s, N> {
    /// Per-clause column extraction specs.
    pub(super) specs: &'s [CompiledExtractSpec],
    /// File metadata context.
    pub(super) file: FileContext<'s>,
    /// Raised once any non-empty structural hit chunk has been processed.
    pub(super) saw_any_hits: Flag,
    /// Accumulated Stage-1 extraction rows and policy/directive state.
    pub(super) out: ExtractOutState<N>,
    /// Deferred file-stream and group-window rows accumulated across chunks.
    pub(super) deferred: DeferredQueue<N>,
    /// Reusable cell accumulator for projecting Stage-1 rows.
    pub(super) cells: Vec<EvalCell>,
}

/// Scope kind of one parsed comment directive for unused-directive auditing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectiveScope {
    /// Applies to the entire file.
    File,
    /// Applies to an inclusive range of zero-based line numbers.
    Lines {
        /// First suppressed line index.
        start: Count,
        /// Last suppressed line index.
        end: Count,
    },
    /// Applies to a byte-span range.
    Range(MarkedRange),
}

/// One listed code entry inside a parsed directive.
pub(super) struct DirectiveCode<'a> {
    /// Raw rule code bytes named in the directive.
    pub(super) name: RuleDirectiveTarget<'a>,
    /// Raised when this code suppressed at least one hit.
    pub(super) used: Flag,
    /// Raised when this code appeared more than once in the same directive.
    pub(super) duplicate: Flag,
    /// Raised when this code is eligible for unused-directive auditing.
    pub(super) auditable: Flag,
}

/// One parsed comment directive tracked during suppression auditing.
pub(super) struct AuditedDirective<'a> {
    /// Diagnostic span of the directive itself.
    pub(super) span: EvalSpanKey,
    /// Scope covered by the directive.
    pub(super) scope: DirectiveScope,
    /// Raised when the directive has no explicit code list.
    pub(super) blanket: Flag,
    /// Raised when a blanket directive suppressed at least one hit.
    pub(super) blanket_used: Flag,
    /// Explicit rule codes listed in the directive.
    pub(super) codes: Box<[DirectiveCode<'a>]>,
}

/// One open block-disable directive awaiting a matching enable or dedent boundary.
pub(super) struct OpenDisable<'a> {
    /// Listed rule-code targets opened by this disable directive.
    pub(super) key: Box<[RuleDirectiveTarget<'a>]>,
    /// Implicit end offset from dedent or end of file.
    pub(super) implicit_end: Offset,
    /// Index of the corresponding entry in the parsed directive vector.
    pub(super) audit_index: Count,
    /// Raised for flat disable directives that ignore indentation nesting.
    pub(super) flat: Flag,
}

/// Extracted rule code list and blanket flag from one matched directive.
pub(super) struct ParsedCodes<'a> {
    /// Individual rule codes listed in the directive.
    pub(super) codes: Box<[DirectiveCode<'a>]>,
    /// Raised when no explicit code list was matched.
    pub(super) blanket: Flag,
}

/// Outcome of classifying one matched comment directive into a suppression scope.
pub(super) enum DirectiveAction {
    /// Emit an audited directive with the resolved scope.
    Emit(DirectiveScope),
    /// Directive was invalid, ignored, or handled an `enable` close without emitting a scope.
    Skip,
}

/// Lazily initialized per-file comment directive index shared across streaming chunks.
pub(super) enum LazyDirectiveState<'s> {
    /// Comments have not been inspected yet.
    Uninit,
    /// No active comment directives apply to this file.
    Inactive,
    /// Parsed directive marks with incrementally extended logical-line map.
    Ready {
        /// Indexed line and span suppression marks keyed by rule target.
        marks: FxHashMap<RuleDirectiveTarget<'s>, DirectiveMarks>,
        /// Raised when any entry in `marks` contains line-scoped suppressions.
        has_line_marks: Flag,
        /// Monotonically populated physical-line to logical-end-line table.
        line_map: Vec<Count>,
        /// Next physical line index not yet computed in `line_map`.
        line_map_next_line: LineCursor,
    },
}

/// Per-file streaming comment-directive suppressor filtering governed hits per chunk.
pub(super) struct LazyDirectiveFilter<'s> {
    /// Current lazy initialization state.
    pub(super) state: LazyDirectiveState<'s>,
}

/// Discovered window series during classic integer-window classification.
pub(super) enum ClassicWindowSeries<'a> {
    /// No window aggregate has been encountered yet.
    Absent,
    /// Exactly one window aggregate series has been encountered so far.
    Found(&'a Series),
}

/// Running maximum scalar during group-window evaluation over arbitrary expressions.
pub(super) enum BestWinScalar {
    /// No row has produced a scalar yet.
    Absent,
    /// Greatest scalar observed across processed rows so far.
    Found(WinScalar),
}
