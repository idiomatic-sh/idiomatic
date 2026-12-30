//! Stateless profiled `DecisionDagServicePort` implementation.

use super::constants::{INLINE_STACK_CAP, POINT_RESET_FILE};
use super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagScratch, DecisionDagServicePort,
    DecisionDagSessionServicePort, EmitCount,
};
use super::types::{
    DagTrail, DagTrailSlot, FrameSlot, SiblingEdgesCache, TrailIndex, TrieFrameStack,
};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{DedupGen, TRIE_EMPTY, TrieId};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeList;
use ryo_language::{Count, Flag};

mod cursor;
mod cursor_field;
mod dag_emit;
mod gates;
mod lookup;
mod stack;
mod trie_eval;

#[cfg(test)]
impl DecisionDagScratch {
    /// Inspect total direct-leaf hits emitted on this worker scratch (unit tests only).
    pub(crate) const fn direct_leaf_emits_for_test(&self) -> EmitCount {
        self.direct_leaf_emits
    }

    /// Inspect total resume-leaf handoffs emitted on this worker scratch (unit tests only).
    pub(crate) const fn resume_leaf_emits_for_test(&self) -> EmitCount {
        self.resume_leaf_emits
    }
}

/// Stateless contiguous-arena trie dispatcher retaining only instrumentation.
pub(super) struct DecisionDagService<I> {
    /// Performance instrumentation recorder.
    instruments: I,
}

impl<I: Instruments> DecisionDagService<I> {
    /// Construct a new stateless trie dispatch service bound to `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DecisionDagServicePort for DecisionDagService<I> {
    type Kit = I;

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = DecisionDagSessionService<'a, Self, T>
    where
        Self: 'a;

    fn new_scratch(&self) -> DecisionDagScratch {
        DecisionDagScratch {
            node_gen: DedupGen(0),
            dispatched_gen: Vec::new(),
            gen_epoch: DedupGen(0),
            direct_leaf_emits: EmitCount(0),
            resume_leaf_emits: EmitCount(0),
        }
    }

    fn reset_file(&self, scratch: &mut DecisionDagScratch, clause_count: Count) {
        self.instruments
            .measure_leaf(PointName::from(POINT_RESET_FILE), || {
                scratch.node_gen = DedupGen(0);
                if scratch.dispatched_gen.len() < clause_count.0 {
                    scratch.dispatched_gen.resize(clause_count.0, DedupGen(0));
                }
                scratch.dispatched_gen.fill(DedupGen(0));
                scratch.gen_epoch = DedupGen(0);
            });
    }

    #[inline]
    fn dag_kit(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// Per-file trie dispatch session borrowing the instrumentation kit, worker scratch, and one live syntax tree.
pub(super) struct DecisionDagSessionService<'a, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    /// Borrowed instrumentation kit for coarse leaf measurement at the session boundary.
    instruments: &'a Owner::Kit,
    /// Reusable per-worker deduplication state.
    scratch: &'a mut DecisionDagScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
    /// Reusable buffer for field children and node children queries (kept warm per file).
    field_buf: NodeList<T::Node>,
    /// Explicit inline-first stack of deferred trie branches (zero heap allocation in common cases).
    stack: TrieFrameStack<T::Node>,
    /// Persistent inline register trail reset in O(1) per node (avoids per-node array-wide memset).
    trail: DagTrail<T::Node>,
    /// Active path register during one `dispatch` call.
    register: TrailIndex,
    /// Current trie node identifier during one `dispatch` call.
    cur_id: TrieId,
    /// Current deduplication generation for non-capturing clauses.
    dedup_gen: DedupGen,
    /// Current deduplication generation for capturing/streaming clauses.
    non_cap_dedup_gen: DedupGen,
    /// Lazily resolved sibling-edge cache for the current root node.
    sib_edges: SiblingEdgesCache,
}

impl<'a, Owner, T> DecisionDagSessionService<'a, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    /// Construct a per-file trie dispatch session borrowing `instruments`, `scratch`, and `tree`.
    #[inline]
    pub(super) fn new<K>(
        instruments: &'a K,
        scratch: &'a mut DecisionDagScratch,
        tree: &'a T,
    ) -> Self
    where
        K: Instruments,
        Owner: DecisionDagServicePort<Kit = K>,
    {
        Self {
            instruments,
            scratch,
            tree,
            field_buf: NodeList(Vec::new()),
            stack: TrieFrameStack {
                inline: [FrameSlot::Empty; INLINE_STACK_CAP],
                inline_len: Count(0),
                overflow: Vec::new(),
            },
            trail: DagTrail {
                slots: [DagTrailSlot::Empty; MAX_VM_REGS],
                len: TrailIndex(0),
            },
            register: TrailIndex(0),
            cur_id: TRIE_EMPTY,
            dedup_gen: DedupGen(0),
            non_cap_dedup_gen: DedupGen(0),
            sib_edges: SiblingEdgesCache::Unchecked,
        }
    }
}

impl<'a, Owner, T> From<(&'a Owner, &'a mut DecisionDagScratch, &'a T)>
    for DecisionDagSessionService<'a, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    #[inline]
    fn from((owner, scratch, tree): (&'a Owner, &'a mut DecisionDagScratch, &'a T)) -> Self {
        Self::new(owner.dag_kit(), scratch, tree)
    }
}

impl<Owner, T> DecisionDagSessionServicePort<T::Node> for DecisionDagSessionService<'_, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    #[inline]
    fn dispatch(
        &mut self,
        active: ActiveScreenView<'_>,
        input: DecisionDagInput<'_, T::Node>,
        mut out: DecisionDagOutput<'_, T::Node>,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            if !out.candidates.is_empty() {
                out.candidates.clear();
            }
            if !out.resumes.is_empty() {
                out.resumes.clear();
            }
            if trie_eval::trie_is_empty(input.trie_id) == Flag::Raised {
                return Ok(());
            }
            let Ok(root_idx) = usize::try_from(input.trie_id.0) else {
                return Err(WalkError::Library);
            };
            let Some(root_node) = input.program.body.trie_arena.get(root_idx) else {
                return Err(WalkError::Library);
            };
            if trie_eval::trie_is_live(active.trie_live, input.trie_id) == Flag::Lowered {
                return Ok(());
            }
            self.trail.reset_root(input.root, input.root_facts);
            self.register = TrailIndex(0);
            self.cur_id = input.trie_id;
            self.dedup_gen = DedupGen(0);
            self.non_cap_dedup_gen = DedupGen(0);
            self.sib_edges = SiblingEdgesCache::Unchecked;
            let result = self.run_cursor(active, &input, &mut out, root_node);
            if result.is_err() {
                self.stack.reset();
            }
            result
        })
    }
}
