//! Stateless profiled `DecisionDagServicePort` implementation.

use self::cursor::DispatchCursor;
use self::dag_emit::DagTrail;
use self::gates::SiblingEdgesCache;
use self::lookup::{trie_is_empty, trie_is_live};
use self::stack::TrieFrameStack;
use super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagScratch, DecisionDagServicePort,
    DecisionDagSessionServicePort,
};
use super::types::TrailIndex;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::schema::DedupGen;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

mod cursor;
mod dag_emit;
mod gates;
mod lookup;
mod stack;

/// Alias for internal cursor code mutating per-worker deduplication state.
pub(super) type DecisionDagState = DecisionDagScratch;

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
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = DecisionDagReader<'a, Self, T>
    where
        Self: 'a;

    fn new_scratch(&self) -> DecisionDagScratch {
        DecisionDagScratch::empty()
    }

    fn reset_file(&self, scratch: &mut DecisionDagScratch, clause_count: Count) {
        self.instruments
            .measure_leaf(PointName::from(super::constants::POINT_RESET_FILE), || {
                scratch.node_gen = DedupGen(0);
                if scratch.dispatched_gen.len() < clause_count.0 {
                    scratch.dispatched_gen.resize(clause_count.0, DedupGen(0));
                }
                scratch.dispatched_gen.fill(DedupGen(0));
                scratch.gen_epoch = DedupGen(0);
            });
    }
}

/// Per-file trie dispatch reader borrowing the stateless service, worker scratch, and one live syntax tree.
pub(super) struct DecisionDagReader<'a, Owner, T: SyntaxTreeServicePort> {
    /// Immutable borrow of the owning trie-dispatch service.
    owner: &'a Owner,
    /// Reusable per-worker deduplication state.
    scratch: &'a mut DecisionDagScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
    /// Reusable buffer for field children and node children queries (kept warm per file).
    field_buf: Vec<T::Node>,
    /// Explicit inline-first stack of deferred trie branches (zero heap allocation in common cases).
    stack: TrieFrameStack<T::Node>,
    /// Persistent inline register trail reset in O(1) per node (avoids per-node array-wide memset).
    trail: DagTrail<T::Node>,
}

impl<'a, Owner, T: SyntaxTreeServicePort> DecisionDagReader<'a, Owner, T> {
    /// Bind a trie-dispatch service, worker scratch, and syntax tree for one file walk.
    #[inline]
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut DecisionDagScratch, tree: &'a T) -> Self {
        Self {
            owner,
            scratch,
            tree,
            field_buf: Vec::new(),
            stack: TrieFrameStack::empty(),
            trail: DagTrail::empty(),
        }
    }
}

impl<'a, Owner, T: SyntaxTreeServicePort> From<(&'a Owner, &'a mut DecisionDagScratch, &'a T)>
    for DecisionDagReader<'a, Owner, T>
{
    #[inline]
    fn from((owner, scratch, tree): (&'a Owner, &'a mut DecisionDagScratch, &'a T)) -> Self {
        Self::with(owner, scratch, tree)
    }
}

impl<I: Instruments, T: SyntaxTreeServicePort> DecisionDagSessionServicePort<T::Node>
    for DecisionDagReader<'_, DecisionDagService<I>, T>
{
    #[inline]
    fn dispatch(
        &mut self,
        active: ActiveScreenView<'_>,
        input: DecisionDagInput<'_, T::Node>,
        out: DecisionDagOutput<'_, T::Node>,
    ) -> Result<(), WalkError> {
        let state = &mut *self.scratch;
        let tree = self.tree;
        let field_buf = &mut self.field_buf;
        let stack = &mut self.stack;
        let trail = &mut self.trail;
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                if !out.candidates.is_empty() {
                    out.candidates.clear();
                }
                if !out.resumes.is_empty() {
                    out.resumes.clear();
                }
                if trie_is_empty(input.trie_id) == Flag::Raised {
                    return Ok(());
                }
                let Ok(root_idx) = usize::try_from(input.trie_id.0) else {
                    return Err(WalkError::Library);
                };
                let Some(root_node) = input.program.body.trie_arena.get(root_idx) else {
                    return Err(WalkError::Library);
                };
                if trie_is_live(active.trie_live, input.trie_id) == Flag::Lowered {
                    return Ok(());
                }
                trail.reset_root(input.root, input.root_facts);
                let mut cursor = DispatchCursor {
                    register: TrailIndex(0),
                    cur_id: input.trie_id,
                    dedup_gen: DedupGen(0),
                    non_cap_dedup_gen: DedupGen(0),
                    trail,
                    sib_edges: SiblingEdgesCache::Unchecked,
                    state,
                    field_buf,
                    stack,
                    out,
                };
                let result = cursor.run(tree, active, &input, root_node);
                if result.is_err() {
                    cursor.stack.reset();
                }
                result
            })
    }
}
