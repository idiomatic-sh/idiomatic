//! A parser and consumer bound before visiting a source.
use crate::NameText;
use crate::SyntaxAcceptance;
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::FileFacts;

use crate::TokenDemand;

/// Parser session bound to one consumer.
pub trait SyntaxSessionServicePort {
    /// Deliver grammar events directly to the consumer.
    ///
    /// # Errors
    ///
    /// Reports a parser failure or offsets outside the event representation.
    fn visit(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError>;
}
