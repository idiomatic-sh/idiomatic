//! Profiled `TrieDispatchServicePort` implementation.

mod cursor;
mod gates;
mod lookup;
mod stack;

use self::cursor::{DispatchCursor, run_cursor_loop};
use self::gates::SiblingEdgesCache;
use self::lookup::{trie_is_empty, trie_is_live};
use self::stack::TrieFrameStack;
use super::interface::{
    TrieDispatchInput, TrieDispatchServicePort, TrieDispatchSessionServicePort,
};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::schema::{ClauseId, DedupGen};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

/// Reusable per-file deduplication state owned by `TrieDispatchService`.
pub(super) struct TrieDispatchState {
    /// Monotonic generation counter incremented when fan-out requires deduplication.
    pub(super) node_gen: DedupGen,
    /// Last generation in which each clause was emitted.
    pub(super) dispatched_gen: Vec<DedupGen>,
    /// Current generation epoch used to detect wrap-around.
    pub(super) gen_epoch: DedupGen,
}

/// Contiguous-arena trie dispatcher with per-file deduplication state and instrumentation.
pub(super) struct TrieDispatchService<I> {
    /// Performance instrumentation recorder.
    instruments: I,
    /// Reusable deduplication state reset once per file.
    state: TrieDispatchState,
}

impl<I: Instruments> TrieDispatchService<I> {
    /// Construct a new trie dispatch service bound to `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            state: TrieDispatchState {
                node_gen: DedupGen(0),
                dispatched_gen: Vec::new(),
                gen_epoch: DedupGen(0),
            },
        }
    }
}

impl<I: Instruments> TrieDispatchServicePort for TrieDispatchService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TrieDispatchReader<'a, Self, T>
    where
        Self: 'a;

    fn reset_file(&mut self, clause_count: Count) {
        let state = &mut self.state;
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                state.node_gen = DedupGen(0);
                if state.dispatched_gen.len() < clause_count.0 {
                    state.dispatched_gen.resize(clause_count.0, DedupGen(0));
                }
                state.dispatched_gen.fill(DedupGen(0));
                state.gen_epoch = DedupGen(0);
            });
    }
}

/// Per-file trie dispatch reader borrowing the owning trie-dispatch service and one live syntax tree.
pub(super) struct TrieDispatchReader<'a, Owner, T: SyntaxTreeServicePort> {
    /// Mutable borrow of the owning trie-dispatch service.
    owner: &'a mut Owner,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
    /// Reusable buffer for field children and node children queries.
    field_buf: Vec<T::Node>,
    /// Explicit inline-first stack of deferred trie branches (zero heap allocation in common cases).
    stack: TrieFrameStack<T::Node>,
}

impl<'a, Owner, T: SyntaxTreeServicePort> TrieDispatchReader<'a, Owner, T> {
    /// Bind a trie-dispatch service and syntax tree for one file walk.
    #[inline]
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self {
            owner,
            tree,
            field_buf: Vec::new(),
            stack: TrieFrameStack::empty(),
        }
    }
}

impl<'a, Owner, T: SyntaxTreeServicePort> From<(&'a mut Owner, &'a T)>
    for TrieDispatchReader<'a, Owner, T>
{
    #[inline]
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}

impl<I: Instruments, T: SyntaxTreeServicePort> TrieDispatchSessionServicePort<T::Node>
    for TrieDispatchReader<'_, TrieDispatchService<I>, T>
{
    #[inline]
    fn dispatch(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TrieDispatchInput<'_, T::Node>,
        out: &mut Vec<ClauseId>,
    ) -> Result<(), WalkError> {
        let state = &mut self.owner.state;
        let tree = self.tree;
        let field_buf = &mut self.field_buf;
        let stack = &mut self.stack;
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                if !out.is_empty() {
                    out.clear();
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
                let mut cursor = DispatchCursor {
                    cur: input.root,
                    cur_facts: input.root_facts,
                    cur_id: input.trie_id,
                    dedup_gen: DedupGen(0),
                    sib_edges: SiblingEdgesCache::Unchecked,
                    state,
                    field_buf,
                    stack,
                };
                run_cursor_loop(tree, active, &input, root_node, &mut cursor, out)
            })
    }
}
