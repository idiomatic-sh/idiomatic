//! A matcher is the sink for the parser, and exposes only successful bindings.
use crate::pack_compile::schema::BoundCandidate;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

use crate::pack_compile::schema::AnchorProgram;
use ryo_language::author::types::ByteSlice;

/// Opens independent matchers for the lifetime of a file.
pub trait AnchorMatchServicePort {
    /// Traversal retaining a borrow of the caller's source.
    type Sink<'a>: AnchorSinkServicePort
    where
        Self: 'a;
    /// Begin a balanced visit.
    fn open<'a>(&'a self, program: &'a AnchorProgram, source: ByteSlice<'a>) -> Self::Sink<'a>;
}

/// Matches one borrowed source.
pub trait AnchorSinkServicePort: SyntaxVisitServicePort {
    /// Consume a balanced traversal. Publication is deferred until parser acceptance.
    ///
    /// # Errors
    ///
    /// Rejects an unbalanced stream or invalid source ranges.
    fn finish(self) -> Result<Vec<BoundCandidate>, WalkError>;
}
