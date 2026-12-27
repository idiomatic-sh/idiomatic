//! Outbound contract for borrowing a parsed Rust syntax tree without a shadow copy.

use crate::domain::syntax::types::Directive;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Parser-backed native syntax-tree provider for Rust files.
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

    /// Immutable provider capability contract validated at pack compilation time.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Behavioral identity digest encoding parser dialect/settings for warm-cache isolation.
    fn provider_identity(&self) -> String;

    /// Read scoped lint-level directives from parsed Rust attributes.
    fn directives(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    );
}
