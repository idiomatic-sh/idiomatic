//! Parser session bound to reusable worker storage and one tree consumer.

use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_tree::schema::FlowDemand;
use crate::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use crate::{NameText, SyntaxAcceptance, TokenDemand};

/// Language parser that lends a zero-copy native tree within its storage scope.
pub trait SyntaxTreeProviderServicePort: Sized {
    /// Reusable worker-local parser storage (for example, an AST arena).
    type Storage;

    /// Allocate fresh reusable parser storage for one worker.
    fn storage(&self) -> Self::Storage;

    /// Static grammar vocabulary (kinds, fields, fixed names, and production closures).
    fn grammar(&self) -> WalkVocabulary;

    /// Borrowed session binding this provider, one consumer, and worker storage.
    type Session<'a, C: TreeConsumerServicePort + 'a>: SyntaxTreeSessionServicePort
        + From<(&'a Self, &'a mut C, &'a mut Self::Storage)>
    where
        Self: 'a;
}

/// Bound parser session accepting only per-file call data.
pub trait SyntaxTreeSessionServicePort {
    /// Parse `source` once with the requested `demand` and lend the native tree
    /// to the bound consumer before releasing temporary parse state.
    ///
    /// # Errors
    /// Propagates encoding, parser, or consumer failures.
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError>;
}
