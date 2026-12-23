//! Parser selection.
use crate::TokenDemand;
use crate::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use crate::{NameText, connection::errors::WalkError};
/// Bytes borrowed from a single file.
type Source<'a> = &'a [u8];
/// Worker parser.
pub trait SyntaxTreeProviderServicePort: Sized {
    /// Reusable buffers.
    type Storage;
    /// Start an independent worker.
    fn storage(&self) -> Self::Storage;
    /// Bind both endpoints.
    type Session<'a, C: TreeConsumerServicePort + 'a>: SyntaxTreeSessionServicePort
        + From<(&'a Self, &'a mut C, &'a mut Self::Storage)>
    where
        Self: 'a;
}
/// Bound parser.
pub trait SyntaxTreeSessionServicePort {
    /// Parse once and lend the result.
    /// # Errors
    /// Propagates parser and consumer failures.
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: Source<'_>,
        tokens: TokenDemand,
    ) -> Result<(), WalkError>;
}
