//! Outbound contract for borrowing a parsed Python syntax tree without a shadow copy.

use ryo_language::ProviderCapabilities;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Parser-backed native syntax-tree provider for Python files.
pub(crate) trait SyntaxTreeOutboundPort: Send + Sync + 'static {
    /// Worker-local reusable parse scratch retained across files.
    type Storage: Send + 'static;

    /// Bound session lending one parsed native tree to `C` per file.
    type Session<'a, C: TreeConsumerServicePort + 'a>: SyntaxTreeSessionServicePort
        + From<(&'a Self, TreeSessionContext<'a, C, Self::Storage>)>
    where
        Self: 'a;

    /// Allocate worker-local scratch once per worker thread.
    fn storage(&self) -> Self::Storage;

    /// Immutable provider capability contract validated at pack compilation time.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Behavioral identity digest encoding parser settings for warm-cache isolation.
    fn provider_identity(&self) -> ProviderIdentity;
}
