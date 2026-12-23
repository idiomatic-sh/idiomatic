//! A matcher is the sink for the parser, and exposes only successful bindings.
use super::schema::{FileCoordinates, GuardTest};
use crate::pack_compile::schema::AnchorHit;
use ryo_language::TokenDemand;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

use crate::pack_compile::schema::AnchorProgram;
use ryo_language::author::types::ByteSlice;

use crate::anchor_match::schema::GuardFailure;

/// Opens independent matchers for the lifetime of a file.
pub trait AnchorMatchServicePort {
    /// Evaluate a predicate on an expanded or materialized tuple.
    /// # Errors
    /// Report an undefined operand or an unsatisfied comparison.
    fn matches_guard(&self, test: GuardTest<'_>) -> Result<(), GuardFailure>;
    /// Traversal retaining a borrow of the caller's source.
    type Sink<'a>: AnchorSinkServicePort
    where
        Self: 'a;
    /// Begin a balanced visit.
    fn open<'a>(
        &'a self,
        program: &'a AnchorProgram,
        source: ByteSlice<'a>,
        file: &'a FileCoordinates<'a>,
    ) -> Self::Sink<'a>;
}

/// Matches one borrowed source.
pub trait AnchorSinkServicePort: SyntaxVisitServicePort {
    /// Lexical event demand after per-file admission.
    fn file_token_demand(&self) -> TokenDemand;
    /// Consume a balanced traversal. Publication is deferred until parser acceptance.
    ///
    /// # Errors
    ///
    /// Rejects an unbalanced stream, invalid source ranges or a missing request pass.
    fn finish(self) -> Result<Vec<AnchorHit>, WalkError>;
}
