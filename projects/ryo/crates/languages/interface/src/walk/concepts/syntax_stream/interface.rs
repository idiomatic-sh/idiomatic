//! Construction of provider sessions bound to engine visitors.
use super::schema::SyntaxValue;
use crate::SyntaxProperty;
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use crate::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

/// Byte compared before contextual decoding.
type PrefixByte = u8;

/// Grammar-only streaming capability of a registered worker.
pub trait SyntaxStreamServicePort: Sized {
    /// A source reader borrowing the worker and consumer for the entire session.
    type Session<'a, Sink: SyntaxVisitServicePort + 'a>: SyntaxSessionServicePort
        + From<(&'a Self, &'a mut Sink)>
    where
        Self: 'a;
    /// File-relative properties this provider can resolve during a visit.
    fn contextual(&self) -> &'static [SyntaxProperty];
    /// Vocabulary used to bind patterns before visiting any file.
    fn grammar(&self) -> WalkVocabulary;
    /// Bytes required to agree before the first context-dependent literal or comment.
    fn expression_prefix<'a>(&self, source: ByteSlice<'a>)
    -> impl Iterator<Item = PrefixByte> + 'a;
    /// Read a fact from the original bytes of one surviving capture.
    fn fact(&self, source: ByteSlice<'_>, property: SyntaxProperty) -> SyntaxValue;
}
