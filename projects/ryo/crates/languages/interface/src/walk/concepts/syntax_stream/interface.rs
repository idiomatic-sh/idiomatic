//! Construction of provider sessions bound to engine visitors.
use super::schema::SyntaxValue;
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use crate::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use crate::{NameText, SyntaxProperty};

/// Byte compared before contextual decoding.
type PrefixByte = u8;

/// Grammar-only streaming capability of a registered worker.
pub trait SyntaxStreamServicePort: Sized {
    /// Leading bytes that represent themselves in a binding's name.
    /// A grammar with no binding identity property has an empty alphabet.
    const BINDING_BYTES: &'static [u8];

    /// Reusable parser storage owned by a single execution worker.
    type Storage: Default;
    /// A source reader borrowing the worker and consumer for the entire session.
    type Session<'a, Sink: SyntaxVisitServicePort + 'a>: SyntaxSessionServicePort
        + From<(&'a Self, &'a mut Sink, &'a mut Self::Storage)>
    where
        Self: 'a;
    /// File-relative properties this provider can resolve during a visit.
    fn contextual(&self) -> &'static [SyntaxProperty];
    /// Vocabulary used to bind patterns before visiting any file.
    fn grammar(&self) -> WalkVocabulary;
    /// Bytes required to agree before the first context-dependent literal or comment.
    fn expression_prefix<'a>(&self, source: ByteSlice<'a>)
    -> impl Iterator<Item = PrefixByte> + 'a;
    /// Read a fact from the original bytes of one surviving capture in its file's dialect.
    fn fact(
        &self,
        storage: &mut Self::Storage,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue;
}
