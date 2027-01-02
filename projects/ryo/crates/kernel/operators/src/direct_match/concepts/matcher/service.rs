//! Zero-alloc flat register bytecode matcher session and entrypoints.

use super::constants::POINT_NEW_SCRATCH;
use super::interface::{
    MatcherLexicalSessionServicePort, MatcherServicePort, MatcherSessionServicePort,
};
#[cfg(test)]
use super::schema::{
    AncCount, MemoNodeIdx, PrefixHistory, PrefixLookup, PrefixRecord, SignificantOrdinalRange,
    TokenLocation,
};
use super::schema::{
    AxisStep, BuildGen, ExpansionExp, MatchFlow, OwnerIdx, OwnerInterval, PreorderPos, RegIdx,
    RootNode, RootTokenState, StopRegionId, StopScopeKey, SubLen, TreeDepth, WorkSteps,
};
#[cfg(test)]
use super::types::{
    BuildScratchMarks, DescKeyCache, DirectItemsCache, DirectItemsSlot, PrefixIndex, PrefixScan,
    PrefixStack, TokenRanks,
};
use super::types::{
    CachedDirectItem, MatchScratch, MatcherState, MatcherWorkerScratch, RootTokenCache,
    TokenRootAnchor, VmMatchTarget,
};
use crate::direct_match::concepts::decision_dag::interface::DagResumeHit;
#[cfg(test)]
use crate::direct_match::concepts::program_ir::schema::AncCountQuery;
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, ClauseId, InlineKinds, KindFilter, KindSpec, LexicalNoNode,
};
#[cfg(test)]
use crate::direct_match::concepts::vm_ir::schema::{EdgeId, SourceBytes};
use crate::direct_match::concepts::vm_ops::schema::{CompiledChildThrough, DirectItemsGranularity};
use crate::direct_match::schema::{CompiledClause, DirectProgram};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
#[cfg(test)]
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, NodeFacts};
use ryo_language::{Count, FieldCode, Flag, KindBits};
#[cfg(test)]
use std::cmp::Ordering;
#[cfg(test)]
use std::hash::Hash;

mod anc_counts;
mod axes;
mod axes_ancestors;
mod axes_child;
mod axes_child_through;
mod cache;
mod checks;
mod descendant;
mod descendant_keyed;
mod descendant_keyed_cursor;
mod descendant_keyed_escalate;
mod descendant_keyed_euler;
mod descendant_keyed_index;
mod descendant_keyed_probe;
mod descendant_keyed_shards;
mod descendant_keyed_stop_scope;
mod dispatch;
mod dispatch_axes;
mod keyed;
mod keyed_extract;
mod keyed_probe;
mod lexical;
mod lexical_axis;
mod lexical_checks;
mod local;
mod local_join;
mod session;
mod session_end_sub;
mod session_reclaim;
mod sib_cache;
mod sibling;
mod sibling_items;
mod slots_buf;
mod worker_scratch;

/// Dispatch transition returned by inline opcode helpers back to `exec_ops`.
enum OpStep {
    Next,
    Jump(Count),
    Return(MatchFlow),
}

/// Bundled inline `VmOp::FieldNode` fields for `exec_field_node_op`.
#[derive(Clone, Copy)]
struct FieldNodeOp {
    src: RegIdx,
    dst: RegIdx,
    field: FieldCode,
    kinds: InlineKinds,
    sub_len: SubLen,
    exec: AxisExec,
    anc: AncScope,
}

/// Bundled inline `VmOp::ParentNode` fields for `exec_parent_node_op`.
#[derive(Clone, Copy)]
struct ParentNodeOp {
    src: RegIdx,
    dst: RegIdx,
    kinds: InlineKinds,
    sub_len: SubLen,
    exec: AxisExec,
    anc: AncScope,
}

/// Bundled inputs for executing a pre-resolved field-child axis.
#[derive(Clone, Copy)]
struct FieldNodeResolved<'a, Node> {
    owner_node: Node,
    owner_kind: KindBits,
    field: FieldCode,
    resolved: FieldChild<Node>,
    kinds: KindSpec<'a>,
    anc: AncScope,
}

/// Closed result of resolving the immediate parent frame of a VM candidate.
enum ImmediateParent<Node> {
    Absent,
    Found(AncestorFrame<Node>),
}

/// Skip outcome for a general axis instruction during cacheable `CollectKeys`.
enum CollectKeysAxisSkip {
    Run,
    SkipTo(Count),
}

/// Optional leading token-owner frame prepended to the ancestor chain.
#[derive(Clone, Copy)]
enum TokenOwnerFrame<Node> {
    None,
    Present(AncestorFrame<Node>),
}

/// Resolved ancestor frame and remaining `(base_len, extra_len)` prefixes above it.
#[derive(Clone, Copy)]
struct AncFrameSlice<Node> {
    frame: AncestorFrame<Node>,
    next_base_len: Count,
    next_extra_len: Count,
}

/// Outcome of indexing into the combined ancestor stack.
#[derive(Clone, Copy)]
enum AncStepTarget<Node> {
    Missing,
    Frame(AncFrameSlice<Node>),
}

/// Outcome of one memoized ancestor-chain walk paired with its `AxisStep`.
#[derive(Clone, Copy)]
struct AncChainWalkResult {
    matched: Flag,
    step: AxisStep,
}

/// Borrowed `through` traversal context shared across iterative wrapper steps.
#[derive(Clone, Copy)]
struct ThroughCtx<'a> {
    kinds: &'a KindFilter,
    through: &'a CompiledChildThrough,
    anc: AncScope,
    field_idx: Count,
}

/// Bundled child node handle and cached facts passed through `through` unwrapping.
#[derive(Clone, Copy)]
struct ChildNodeItem<Node> {
    node: Node,
    facts: NodeFacts,
}

/// Outcome of fetching one direct item from `DirectItemsCache`.
#[derive(Clone, Copy)]
enum DirectItemLookup<Node> {
    Absent,
    Found(CachedDirectItem<Node>),
}

/// Direct-item lookup paired with the validated cache slot index.
#[derive(Clone, Copy)]
struct DirectItemFetch<Node> {
    lookup: DirectItemLookup<Node>,
    valid_sidx: Count,
}

/// Outcome of locating the enclosing parent frame for a sibling or child-keyed axis.
#[derive(Clone, Copy)]
enum ParentLookup<Node> {
    Absent,
    Found(AncestorFrame<Node>),
}

/// Outcome of locating `owner` inside its parent's cached direct-items list.
#[derive(Clone, Copy)]
enum OwnerItemPos {
    Absent,
    Found { pos: Count, len: Count },
}

/// Bundled sibling slice location for unkeyed sibling scan helpers.
#[derive(Clone, Copy)]
struct SiblingTarget<Node> {
    parent: AncestorFrame<Node>,
    sidx: Count,
    pos: Count,
    len: Count,
    actual_granularity: DirectItemsGranularity,
}

/// Step outcome paired with the validated direct-items cache slot for keyed sibling probing.
#[derive(Clone, Copy)]
struct KeyedCandStep {
    step: AxisStep,
    valid_sidx: Count,
}

/// Internal lookup or cursor result paired with accounted `WorkSteps`.
#[derive(Clone, Copy)]
struct StepOut<T> {
    value: T,
    steps: WorkSteps,
}

/// Candidate descriptor bundled for `index_desc_candidate`.
#[derive(Clone, Copy)]
struct DescCandEntry<Node> {
    node: Node,
    facts: NodeFacts,
    enter: PreorderPos,
    stop_region: StopRegionId,
}

/// Swept-node DFS traversal cursor tracking preorder entry IDs and enclosing stop regions.
#[derive(Clone, Copy)]
struct SweepCursor {
    next_enter: PreorderPos,
    cur_stop: StopRegionId,
}

/// Request parameters for building a new structural descendant index slot.
#[derive(Clone, Copy)]
struct BuildIndexReq<Node> {
    dslot: Count,
    edge_idx: Count,
    root_depth: TreeDepth,
    scope: StopScopeKey,
    owner_node: Node,
    owner_facts: NodeFacts,
}

/// Node entry payload bundled for `enter_sweep_node`.
#[derive(Clone, Copy)]
struct SweepEnterNode<Node> {
    node: Node,
    owner_facts: NodeFacts,
    cursor: SweepCursor,
}

/// Outcome of indexing into `[base_ancestors..., extra_ancestors...]` at an exact tree depth.
#[derive(Clone, Copy)]
enum AncAt<Node> {
    Absent,
    Frame(AncestorFrame<Node>),
}

/// Outcome of looking up an owner node inside `DescKeyIndex::owners`.
#[derive(Clone, Copy)]
enum OwnerLookup<Node> {
    Absent,
    Found(OwnerInterval<Node>),
}

/// Outcome of looking up an active shard entry inside an `EdgeShardList`.
#[derive(Clone, Copy)]
enum EntryFound {
    Absent,
    At(OwnerIdx),
}

/// Resolved covering shard hit coordinates for probing one owner node.
#[derive(Clone, Copy)]
struct ShardHit {
    dslot: Count,
    build_gen: BuildGen,
    owner_enter: PreorderPos,
    owner_exit: PreorderPos,
    owner_region: StopRegionId,
    owner_abs_off: Count,
}

/// Outcome of structural shard lookup for `(EdgeId, StopScopeKey, owner_node)`.
#[derive(Clone, Copy)]
enum ShardLookup {
    Miss,
    Empty,
    Hit(ShardHit),
}

/// Covering shard entry match before resolving owner intervals.
#[derive(Clone, Copy)]
enum ShardMatch {
    Miss,
    Root(OwnerIdx),
    Ancestor(OwnerIdx),
}

/// Geometric upward shard escalation plan returned by `plan_escalation_jump`.
#[derive(Clone, Copy)]
struct EscalationPlan {
    desired_jump: Count,
    expansion_exp: ExpansionExp,
}

/// Validated upward escalation target passed to `build_escalated_shard`.
#[derive(Clone, Copy)]
struct EscalationTarget {
    scope: StopScopeKey,
    actual_jump: Count,
    expansion_exp: ExpansionExp,
}

/// Newly allocated structural shard slot and edge-list coordinates.
#[derive(Clone, Copy)]
pub(super) struct AllocatedShard {
    pub(super) dslot: Count,
    pub(super) edge_idx: Count,
}

/// Slot and generation produced by an escalated shard build.
#[derive(Clone, Copy)]
struct EscalatedBuildOut {
    dslot: Count,
    build_gen: BuildGen,
}

/// Saved ancestor state trimmed before building an escalated shard and restored afterward.
#[derive(Clone, Copy)]
struct TrimmedAncestors<'a, Node> {
    saved_base: &'a [AncestorFrame<Node>],
    tail_start: Count,
    tail_len: Count,
    saved_counts_pos: Count,
}

/// Stateless concrete `MatcherServicePort` retaining only the instrumentation kit.
pub(super) struct MatcherService<I> {
    /// Instrumentation kit borrowed into per-file matcher sessions.
    instruments: I,
}

impl<I> MatcherService<I>
where
    I: Instruments,
{
    /// Construct a stateless `MatcherService` retaining `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Allocate a standalone `MatcherState` for unit tests.
    #[cfg(test)]
    pub(super) fn new_state_for_test<Node: Copy>(&self) -> MatcherState<Node> {
        cache::new_state()
    }
    /// Allocate an empty `PrefixStack` for unit tests.
    #[cfg(test)]
    pub(super) const fn new_prefix_stack_for_test<Node>(&self) -> PrefixStack<Node> {
        sib_cache::new_prefix_stack()
    }
    /// Construct a cached direct-item token after `prefix` for unit tests.
    #[cfg(test)]
    pub(super) fn direct_item_token_after_for_test<Node>(
        &self,
        prefix: &[CachedDirectItem<Node>],
        token: SyntaxToken,
        idx: Count,
    ) -> CachedDirectItem<Node> {
        sib_cache::direct_item_token_after(prefix, token, idx)
    }
    /// Return the exclusive end of the last significant sibling in `prefix` for unit tests.
    #[cfg(test)]
    pub(super) fn direct_item_significant_end_for_test<Node>(
        &self,
        prefix: &[CachedDirectItem<Node>],
    ) -> Count {
        sib_cache::direct_item_significant_end(prefix)
    }
    /// Subtract one ancestor kind from `counts` for unit tests.
    #[cfg(test)]
    pub(super) fn anc_counts_sub_kind_for_test(
        &self,
        counts: &mut [AncCount],
        queries: &[AncCountQuery],
        kind: KindBits,
    ) -> Result<(), WalkError> {
        anc_counts::anc_counts_sub_kind(counts, queries, kind)
    }
    /// Restore `anc_query_counts` from `pos` for unit tests.
    #[cfg(test)]
    pub(super) fn restore_anc_counts_for_test<Node: Copy>(
        &self,
        state: &mut MatcherState<Node>,
        pos: Count,
    ) -> Result<(), WalkError> {
        state.restore_anc_counts(pos)
    }
    /// Evict per-file probe memos if any reached the ceiling for unit tests.
    #[cfg(test)]
    pub(super) fn maybe_evict_memos_for_test<Node: Copy>(&self, state: &mut MatcherState<Node>) {
        state.maybe_evict_memos();
    }
    /// Intern `node` into `state.memo_nodes` for unit tests.
    #[cfg(test)]
    pub(super) fn intern_memo_node_for_test<Node: Copy>(
        &self,
        state: &mut MatcherState<Node>,
        node: Node,
    ) -> Result<MemoNodeIdx, WalkError> {
        state.intern_memo_node(node)
    }
    /// Rewind descendant build scratch stacks back to `marks` for unit tests.
    #[cfg(test)]
    pub(super) fn release_build_scratch_for_test<Node>(
        &self,
        cache: &mut DescKeyCache<Node>,
        marks: BuildScratchMarks,
    ) {
        cache.release_build_scratch(marks);
    }
    /// Unpin a descendant cache slot for unit tests.
    #[cfg(test)]
    pub(super) fn unpin_slot_for_test<Node>(
        &self,
        cache: &mut DescKeyCache<Node>,
        dslot: Count,
    ) -> Result<(), WalkError> {
        cache.unpin_slot(dslot)
    }
    /// Allocate a root structural descendant shard for unit tests.
    #[cfg(test)]
    pub(super) fn alloc_root_shard_for_test<Node: Copy + PartialEq>(
        &self,
        cache: &mut DescKeyCache<Node>,
        edge: EdgeId,
        root_node: Node,
        root_facts: NodeFacts,
    ) -> Result<AllocatedShard, WalkError> {
        cache.alloc_shard(
            edge,
            StopScopeKey::WholeFile,
            root_node,
            root_facts,
            TreeDepth(0),
            RootNode::Unset,
            ExpansionExp(0),
        )
    }
    /// Project token ranks for `owner` from `items` for unit tests.
    #[cfg(test)]
    pub(super) fn token_ranks_project_for_test<Node: Copy + Eq + Hash>(
        &self,
        ranks: &mut TokenRanks<Node>,
        owner: Node,
        items: &[CachedDirectItem<Node>],
    ) -> SignificantOrdinalRange {
        ranks.project(owner, items)
    }
    /// Read one projected token rank for unit tests.
    #[cfg(test)]
    pub(super) fn token_ranks_at_for_test<Node: Eq + Hash>(
        &self,
        ranks: &TokenRanks<Node>,
        range: SignificantOrdinalRange,
        rank: Count,
    ) -> Result<TokenLocation, WalkError> {
        ranks.at(range, rank)
    }
    /// Borrow a `PrefixIndex` projection from `stack` for unit tests.
    #[cfg(test)]
    pub(super) fn prefix_stack_projection_for_test<'a, Node: Eq>(
        &self,
        stack: &'a mut PrefixStack<Node>,
        depth: Count,
        parent: Node,
        improves: Ordering,
        items: &[CachedDirectItem<Node>],
    ) -> Result<PrefixIndex<'a>, WalkError> {
        stack.projection(depth, parent, improves, items)
    }
    /// Read initialized records of a `PrefixScan` for unit tests.
    #[cfg(test)]
    pub(super) fn prefix_scan_records_for_test<'a>(
        &self,
        scan: &PrefixScan,
        history: &'a PrefixHistory,
    ) -> Result<&'a [PrefixRecord], WalkError> {
        scan.records(history)
    }
    /// Extend a `PrefixScan` with `key` at `end` for unit tests.
    #[cfg(test)]
    pub(super) fn prefix_scan_extend_for_test(
        &self,
        scan: &mut PrefixScan,
        history: &mut PrefixHistory,
        end: Count,
        key: SourceBytes<'_>,
        improves: Ordering,
    ) -> Result<Flag, WalkError> {
        scan.extend(history, end, key, improves)
    }
    /// Compare `key` against a `PrefixScan` up to `end` for unit tests.
    #[cfg(test)]
    pub(super) fn prefix_scan_compare_for_test(
        &self,
        scan: &PrefixScan,
        history: &PrefixHistory,
        end: Count,
        key: SourceBytes<'_>,
    ) -> Result<PrefixLookup<Ordering>, WalkError> {
        scan.compare(history, end, key)
    }
    /// Detach a `DirectItemsSlot` for unit tests.
    #[cfg(test)]
    pub(super) fn direct_items_detach_for_test<Node>(
        &self,
        lists: &mut DirectItemsCache<Node>,
        idx: Count,
    ) -> DirectItemsSlot<Node> {
        lists.detach(idx)
    }
    /// Restore a detached `DirectItemsSlot` for unit tests.
    #[cfg(test)]
    pub(super) fn direct_items_restore_for_test<Node>(
        &self,
        lists: &mut DirectItemsCache<Node>,
        idx: Count,
        group: DirectItemsSlot<Node>,
    ) {
        lists.restore(idx, group);
    }
}

impl<I: Instruments> MatcherServicePort for MatcherService<I> {
    type Kit = I;

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = MatcherSessionService<'a, Self, T>
    where
        Self: 'a;

    type LexicalSession<'a, L: LexicalFileServicePort + 'a>
        = MatcherLexicalSessionService<'a, Self, L>
    where
        Self: 'a;

    fn new_scratch(&self) -> MatchScratch {
        self.instruments
            .measure_leaf(PointName::from(POINT_NEW_SCRATCH), || {
                MatchScratch(worker_scratch::new_worker_scratch())
            })
    }

    #[inline]
    fn matcher_kit(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// Per-file bound matcher session borrowing the instrumentation kit, worker scratch home, and one live syntax tree.
pub(super) struct MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Instrumentation kit for coarse leaf measurement at the session boundary.
    instruments: &'a Owner::Kit,
    /// Worker-local scratch storage reclaimed on drop so lifetime-free buffers persist across files.
    scratch_home: &'a mut MatcherWorkerScratch,
    /// Borrowed syntax tree for structural navigation and fact queries.
    tree: &'a T,
    /// Reusable per-file VM scratch buffers and caches.
    state: MatcherState<T::Node>,
}

impl<'a, Owner, T> MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Construct a per-file matcher session borrowing `instruments`, `scratch_home`, and `tree`.
    pub(super) fn new<K>(
        instruments: &'a K,
        scratch_home: &'a mut MatcherWorkerScratch,
        tree: &'a T,
    ) -> Self
    where
        K: Instruments,
        Owner: MatcherServicePort<Kit = K>,
    {
        let state = cache::take_state(scratch_home);
        Self {
            instruments,
            scratch_home,
            tree,
            state,
        }
    }

    /// Borrow internal matcher state for unit tests.
    #[cfg(test)]
    pub(super) const fn state_for_test(&self) -> &MatcherState<T::Node> {
        &self.state
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> Drop
    for MatcherSessionService<'_, Owner, T>
{
    fn drop(&mut self) {
        self.reclaim_session_scratch();
    }
}

impl<'a, Owner: MatcherServicePort, T: SyntaxTreeServicePort>
    From<(&'a Owner, &'a mut MatchScratch, &'a T)> for MatcherSessionService<'a, Owner, T>
{
    fn from((owner, scratch, tree): (&'a Owner, &'a mut MatchScratch, &'a T)) -> Self {
        Self::new(owner.matcher_kit(), &mut scratch.0, tree)
    }
}

impl<Owner, T> MatcherSessionServicePort<T::Node> for MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    #[inline]
    fn reset_for_program(&mut self) {
        self.state.reset_for_program();
    }

    #[inline]
    fn begin_node(&mut self, node: T::Node, cache_root_tokens: RootTokenCache) {
        self.state.root_node = RootNode::Bound(node);
        self.state.root_tokens_state = RootTokenState::Empty;
        self.state.cache_root_tokens = cache_root_tokens;
    }

    #[inline]
    fn match_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, T::Node>,
        cid: ClauseId,
        node: T::Node,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            self.exec_root(target, cid, node, facts, clause)
        })
    }

    #[inline]
    fn match_root_resume(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, T::Node>,
        program: &DirectProgram,
        resume: &DagResumeHit<T::Node>,
        root: T::Node,
        root_facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            self.exec_root_resume(target, program, resume, root, root_facts, clause)
        })
    }

    #[inline]
    fn match_token_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, T::Node>,
        cid: ClauseId,
        anchor: TokenRootAnchor<T::Node>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            self.exec_token_root(target, cid, anchor, clause)
        })
    }
}

/// Per-file bound lexical matcher session borrowing one `LexicalFileServicePort` on a rejected file.
pub(super) struct MatcherLexicalSessionService<'a, Owner, L>
where
    Owner: MatcherServicePort,
    L: LexicalFileServicePort,
{
    /// Instrumentation kit for coarse leaf measurement at the session boundary.
    instruments: &'a Owner::Kit,
    /// Worker-local scratch storage reclaimed on drop so lifetime-free buffers persist across files.
    scratch_home: &'a mut MatcherWorkerScratch,
    /// Borrowed lexical file view for token enumeration and token fact queries.
    lexical: &'a L,
    /// Reusable per-file VM scratch buffers.
    state: MatcherState<LexicalNoNode>,
}

impl<'a, Owner, L> MatcherLexicalSessionService<'a, Owner, L>
where
    Owner: MatcherServicePort,
    L: LexicalFileServicePort,
{
    /// Construct a per-file lexical matcher session borrowing `instruments`, `scratch_home`, and `lexical`.
    pub(super) fn new<K>(
        instruments: &'a K,
        scratch_home: &'a mut MatcherWorkerScratch,
        lexical: &'a L,
    ) -> Self
    where
        K: Instruments,
        Owner: MatcherServicePort<Kit = K>,
    {
        let state = cache::take_lexical_state(scratch_home);
        Self {
            instruments,
            scratch_home,
            lexical,
            state,
        }
    }
}

impl<Owner: MatcherServicePort, L: LexicalFileServicePort> Drop
    for MatcherLexicalSessionService<'_, Owner, L>
{
    fn drop(&mut self) {
        self.reclaim_lexical_scratch();
    }
}

impl<'a, Owner: MatcherServicePort, L: LexicalFileServicePort>
    From<(&'a Owner, &'a mut MatchScratch, &'a L)> for MatcherLexicalSessionService<'a, Owner, L>
{
    fn from((owner, scratch, lexical): (&'a Owner, &'a mut MatchScratch, &'a L)) -> Self {
        Self::new(owner.matcher_kit(), &mut scratch.0, lexical)
    }
}

impl<Owner, L> MatcherLexicalSessionServicePort for MatcherLexicalSessionService<'_, Owner, L>
where
    Owner: MatcherServicePort,
    L: LexicalFileServicePort,
{
    #[inline]
    fn reset_lexical_program(&mut self) {
        self.state.reset_for_program();
    }

    #[inline]
    fn match_lexical_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, LexicalNoNode>,
        cid: ClauseId,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            self.exec_lexical_root(target, cid, facts, clause)
        })
    }

    #[inline]
    fn match_lexical_token_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, LexicalNoNode>,
        cid: ClauseId,
        anchor: TokenRootAnchor<LexicalNoNode>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            self.exec_lexical_token_root(target, cid, anchor, clause)
        })
    }
}
