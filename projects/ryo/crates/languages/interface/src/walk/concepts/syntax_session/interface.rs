//! A parser and consumer bound before visiting a source.
use crate::SyntaxAcceptance;
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::ScopedAnnotation;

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
        source: ByteSlice<'_>,
        demand: TokenDemand,
        annotations: &mut Vec<ScopedAnnotation>,
    ) -> Result<SyntaxAcceptance, WalkError>;
}
