//! Pre-parse file selection and per-production visitor callbacks.

use crate::direct_walk::schema::{AncestorFrame, FileSelection, PreorderId, WalkAction};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{ByteSpan, Count, NameText};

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

/// Pure-value node callback invoked once per visited grammar production.
pub trait NodeVisitorServicePort<Node: Copy + Eq> {
    /// Inspect one production before deciding whether to descend into its children.
    ///
    /// `ancestors` runs from root through immediate parent.
    /// `siblings` holds all direct children of the immediate parent (or `[root]` at root).
    ///
    /// # Errors
    /// Returns a failure to abort traversal immediately.
    fn visit(
        &mut self,
        node: Node,
        facts: NodeFacts,
        ancestors: &[AncestorFrame<Node>],
        siblings: &[Node],
        sibling_index: Count,
        preorder_id: PreorderId,
    ) -> Result<WalkAction, WalkError>;
}
