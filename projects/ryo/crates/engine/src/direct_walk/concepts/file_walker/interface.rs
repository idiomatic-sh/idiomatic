//! Per-file selection and production-only traversal consumer contract.

use crate::direct_walk::concepts::walk_visitor::interface::NodeVisitorServicePort;
use crate::direct_walk::schema::{FileSelection, WalkAction};
use ryo_language::NameText;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitor, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Consumer combining pre-parse directory/file selection with iterative DFS traversal.
pub trait FileWalkerServicePort: TreeConsumerServicePort {
    /// Decide whether to enter or skip an entire directory subtree before listing files.
    ///
    /// # Errors
    /// Propagates visitor refusal.
    fn select_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError>;

    /// Decide whether to skip parsing or parse this file with a token demand.
    ///
    /// # Errors
    /// Propagates visitor refusal.
    fn select_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError>;

    /// Walk one live native tree in preorder, delivering zero-copy slices to `visitor`.
    ///
    /// # Errors
    /// Propagates visitor or tree traversal failures.
    fn walk_tree<T: SyntaxTreeServicePort, N: NodeVisitorServicePort<T::Node>>(
        &mut self,
        tree: &T,
        visitor: &mut N,
    ) -> Result<(), WalkError>;

    /// Walk one live native tree in zero-copy preorder through `SyntaxTreeServicePort::walk_preorder`.
    ///
    /// # Errors
    /// Propagates visitor or tree traversal failures.
    fn walk_preorder<T: SyntaxTreeServicePort, V: PreorderVisitor<T::Node>>(
        &mut self,
        tree: &T,
        visitor: &mut V,
    ) -> Result<(), WalkError>;
}
