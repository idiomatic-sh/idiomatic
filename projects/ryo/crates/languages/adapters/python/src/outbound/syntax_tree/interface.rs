//! Outbound contract for borrowing a parsed Python syntax tree without a shadow copy.

use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Parser-backed native syntax-tree provider for Python files.
pub(crate) trait SyntaxTreeOutboundPort: Send + Sync + 'static {
    /// Worker-local reusable parse scratch retained across files.
    type Storage: Send + 'static;

    /// Bound session lending one parsed native tree to `C` per file.
    type Session<'a, C: TreeConsumerServicePort + 'a>: SyntaxTreeSessionServicePort
        + From<(&'a Self, &'a mut C, &'a mut Self::Storage)>
    where
        Self: 'a;

    /// Allocate worker-local scratch once per worker thread.
    fn storage(&self) -> Self::Storage;
}
