//! Parser session bound to reusable worker storage and one tree consumer.

use super::types::{ProviderIdentity, TreeSessionContext};
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use crate::{NameText, ProviderCapabilities, SyntaxAcceptance};

/// Language parser that lends a zero-copy native tree within its storage scope.
pub trait SyntaxTreeProviderServicePort: Sized {
    /// Reusable worker-local parser storage (for example, an AST arena).
    type Storage;

    /// Allocate fresh reusable parser storage for one worker.
    fn storage(&self) -> Self::Storage;

    /// Static grammar vocabulary (kinds, fields, fixed names, and production closures).
    fn grammar(&self) -> WalkVocabulary;

    /// Immutable provider capability contract validated at pack compilation time.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Behavioral identity digest (parser dialect/version/settings) hashed into
    /// warm-cache fingerprints so differently configured providers never collide.
    fn provider_identity(&self) -> ProviderIdentity;

    /// Borrowed session binding this provider, one consumer, and worker storage.
    type Session<'a, C: TreeConsumerServicePort + 'a>: SyntaxTreeSessionServicePort
        + From<(&'a Self, TreeSessionContext<'a, C, Self::Storage>)>
    where
        Self: 'a;
}

/// Bound parser session accepting only per-file call data.
pub trait SyntaxTreeSessionServicePort {
    /// Parse `source` once and lend the native tree to the bound consumer before
    /// releasing temporary parse state.
    ///
    /// Irrevocable acceptance boundary: invoking `C::Walk` commits the file to
    /// `SyntaxAcceptance::Accepted`. A provider returning `SyntaxAcceptance::Rejected`
    /// must never invoke `C::Walk` (it may only invoke `C::LexicalWalk` for syntax-independent
    /// lexical rules, or skip walking entirely).
    ///
    /// All secondary indices (lexical tokens, comments, semantic/binding/flow tables)
    /// must remain strictly pull-based and lazy on demand.
    ///
    /// # Errors
    /// Propagates encoding, parser, or consumer failures.
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError>;
}
