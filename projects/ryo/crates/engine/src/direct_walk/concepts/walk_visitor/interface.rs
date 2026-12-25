//! Pre-parse file selection and per-production visitor callbacks.

use crate::direct_walk::schema::{
    AncestorFrame, ChildPreload, FileSelection, PreorderId, WalkAction,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{ByteSpan, Count, KindBits, NameText};

/// Engine-side visitor bound to one native tree per parsed file.
pub trait WalkVisitorServicePort: Sized {
    /// Decide before reading a directory whether any active rule can match inside it.
    ///
    /// # Errors
    /// Returns a visitor failure to stop directory traversal.
    fn enter_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError>;

    /// Select whether to skip parsing this file or parse with a token demand.
    ///
    /// # Errors
    /// Returns a visitor failure to stop file processing.
    fn enter_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError>;

    /// Receive a syntax error span emitted by the parser when a file is rejected.
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}

    /// Per-file visitor session borrowing this visitor and one live native tree.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: NodeVisitorServicePort<T::Node>
        + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;
}

/// Borrowed per-node traversal context delivered to `NodeVisitorServicePort::visit`.
#[derive(Clone, Copy, Debug)]
pub struct VisitStep<'a, Node: Copy + Eq> {
    /// Native handle of the visited production.
    pub node: Node,
    /// Structural kind, incoming field, tag, and span of `node`.
    pub facts: NodeFacts,
    /// Ancestor frames from root through immediate parent.
    pub ancestors: &'a [AncestorFrame<Node>],
    /// All direct children of the immediate parent (or `[root]` at root).
    pub siblings: &'a [Node],
    /// Zero-based index of `node` inside `siblings`.
    pub sibling_index: Count,
    /// Direct children of `node`, preloaded zero-copy from the walker's slab when requested.
    pub children: &'a [Node],
    /// Zero-based preorder visit ordinal within the file.
    pub preorder_id: PreorderId,
}

/// Pure-value node callback invoked once per visited grammar production.
pub trait NodeVisitorServicePort<Node: Copy + Eq> {
    /// Decide whether direct children of `kind` should be preloaded zero-copy before `visit`.
    fn preload_children(&self, kind: KindBits) -> ChildPreload;

    /// Inspect one production before deciding whether to descend into its children.
    ///
    /// # Errors
    /// Returns a failure to abort traversal immediately.
    fn visit(&mut self, step: VisitStep<'_, Node>) -> Result<WalkAction, WalkError>;

    /// Finalize per-file visitor state after the preorder walk finishes.
    ///
    /// # Errors
    /// Propagates post-walk evaluation or publication failures.
    fn finish(&mut self) -> Result<(), WalkError>;
}
