//! Service port for traversing the contiguous arena `DispatchTrie` on a visited AST node.

use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::TrieId;
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::Count;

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

/// Per-file trie dispatch session borrowing one service and one live syntax tree.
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

/// Evaluates `DispatchTrie` splits/fields/child-kinds and delivers admitted clause IDs directly.
pub trait TrieDispatchServicePort {
    /// Per-file session borrowing `&'a mut Self` and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: TrieDispatchSessionServicePort<T::Node>
        + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;

    /// Reset per-file deduplication state before starting a new file walk.
    fn reset_file(&mut self, clause_count: Count);
}
