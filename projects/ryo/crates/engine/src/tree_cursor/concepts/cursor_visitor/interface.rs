//! Selection and node callbacks.
use crate::tree_cursor::schema::{FileSelection, PreorderId, WalkAction};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{NameText, connection::errors::WalkError};
/// Select files before parsing.
pub trait CursorVisitorServicePort: Sized {
    /// Select a file.
    /// # Errors
    /// Returns the visitor refusal.
    fn enter_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError>;
    /// Borrow the grammar.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: NodeVisitServicePort<T::Node>
        + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;
}
/// Observe delivered nodes.
pub trait NodeVisitServicePort<Node: Copy + Eq> {
    /// Ancestors run from root through immediate parent.
    /// # Errors
    /// Stops traversal on refusal.
    fn visit(
        &mut self,
        node: Node,
        ancestors: &[Node],
        preorder_id: PreorderId,
    ) -> Result<WalkAction, WalkError>;
}
