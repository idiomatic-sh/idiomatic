//! Construction of provider sessions bound to engine visitors.
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use crate::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

/// Grammar-only streaming capability of a registered worker.
pub trait SyntaxStreamServicePort: Sized {
    /// A source reader borrowing the worker and consumer for the entire session.
    type Session<'a, Sink: SyntaxVisitServicePort + 'a>: SyntaxSessionServicePort
        + From<(&'a Self, &'a mut Sink)>
    where
        Self: 'a;
    /// Vocabulary used to bind patterns before visiting any file.
    fn grammar(&self) -> WalkVocabulary;
}
