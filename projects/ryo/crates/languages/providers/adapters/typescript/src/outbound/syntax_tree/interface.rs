//! Outbound port lending read-only native TypeScript syntax trees to the engine walker.

use crate::domain::syntax::types::Dialect;
use ryo_language::NameText;
use ryo_language::ProviderCapabilities;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Outbound syntax-tree provider exposing pure TypeScript and JavaScript language facts.
pub(crate) trait SyntaxTreeOutboundPort: Sized + Send + Sync + 'static {
    /// Reusable per-worker parser storage.
    type Storage: 'static;

    /// Allocate one reusable parser storage instance per worker.
    fn storage(&self) -> Self::Storage;

    /// Immutable provider capability contract validated at pack compilation time.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Behavioral identity digest encoding parser dialect/settings for warm-cache isolation.
    fn provider_identity(&self) -> ProviderIdentity;

    /// Resolve the TypeScript/JavaScript grammar dialect for a file path.
    ///
    /// # Errors
    /// Returns `WalkError::Unsupported` when the path is not a recognized script extension.
    fn dialect(&self, file: NameText<'_>) -> Result<Dialect, WalkError>;

    /// Borrowed per-file session binding this adapter, a tree consumer, and worker storage.
    type Session<'a, C: TreeConsumerServicePort + 'a>: SyntaxTreeSessionServicePort
        + From<(&'a Self, TreeSessionContext<'a, C, Self::Storage>)>
    where
        Self: 'a;
}
