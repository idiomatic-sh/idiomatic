//! Service port for traversing the contiguous arena `DispatchTrie` on a visited AST node.

use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::TrieId;
use crate::direct_match::schema::{ClauseId, DedupGen, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

/// Reusable per-worker deduplication scratch owned outside stateless [`TrieDispatchServicePort`].
#[derive(Debug)]
pub struct TrieDispatchScratch {
    /// Monotonic generation counter incremented when fan-out requires deduplication.
    pub(super) node_gen: DedupGen,
    /// Last generation in which each clause was emitted.
    pub(super) dispatched_gen: Vec<DedupGen>,
    /// Current generation epoch used to detect wrap-around.
    pub(super) gen_epoch: DedupGen,
}

impl TrieDispatchScratch {
    /// Allocate fresh empty trie-dispatch deduplication scratch.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            node_gen: DedupGen(0),
            dispatched_gen: Vec::new(),
            gen_epoch: DedupGen(0),
        }
    }
}

/// Borrowed inputs for dispatching one AST node through a compiled `DispatchTrie`.
#[derive(Debug)]
pub struct TrieDispatchInput<'a, Node> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Full UTF-8 source bytes for the file.
    pub source: SourceBytes<'a>,
    /// Current ancestor chain from `direct_walk`.
    pub ancestors: &'a [AncestorFrame<Node>],
    /// Visited root node.
    pub root: Node,
    /// Visited root node facts.
    pub root_facts: NodeFacts,
    /// Source slice covering `root_facts.span`.
    pub nbytes: SourceBytes<'a>,
    /// Entry trie node identifier.
    pub trie_id: TrieId,
}

/// Per-file trie dispatch session borrowing one stateless service, worker scratch, and one live syntax tree.
pub trait TrieDispatchSessionServicePort<Node> {
    /// Walk `input.trie_id` starting at `input.root` and append admitted clause IDs to `out`.
    ///
    /// # Errors
    /// Propagates tree fact or span errors.
    fn dispatch(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TrieDispatchInput<'_, Node>,
        out: &mut Vec<ClauseId>,
    ) -> Result<(), WalkError>;
}

/// Stateless evaluator of `DispatchTrie` splits/fields/child-kinds delivering admitted clause IDs directly.
pub trait TrieDispatchServicePort {
    /// Per-file session borrowing `&'a Self`, `&'a mut TrieDispatchScratch`, and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: TrieDispatchSessionServicePort<T::Node>
        + From<(&'a Self, &'a mut TrieDispatchScratch, &'a T)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker trie-dispatch scratch.
    fn new_scratch(&self) -> TrieDispatchScratch;

    /// Reset per-file deduplication state in `scratch` before starting a new file walk.
    fn reset_file(&self, scratch: &mut TrieDispatchScratch, clause_count: Count);
}
