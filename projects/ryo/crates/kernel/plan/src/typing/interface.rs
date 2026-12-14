//! Typing interface run by `Lower::judge`.

use crate::typing::types::{LocatedFault, PreparedTyping, TypedQuery, TypingRefusal};
use ryo_ryoql::CheckedQuery;

/// Runs typed validation over a [`CheckedQuery`] without building an execution plan.
pub trait Typing: Send + Sync {
    /// Validate column kinds, scopes, closed vocabularies, and literal regexes in `query`.
    ///
    /// # Errors
    ///
    /// Returns [`LocatedFault`] when any relation, column, vocabulary word, or operator argument
    /// fails typed validation.
    fn check(&self, query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>>;
}

/// Bind a fresh statement checker for a single query.
pub trait TypingSessionsServicePort: Send + Sync {
    /// Recorder shared by the outer query and its statement checks.
    type Instruments: instrumentation::Instruments;

    /// Borrow the same recorder that the session uses for nested checks.
    fn instruments(&self) -> &Self::Instruments;

    /// Bind all checks to the session's recorder.
    fn session(&self) -> impl StatementTypingServicePort;
}

/// Check the program in declaration order against prepared catalog and vocabulary data.
pub trait StatementTypingServicePort {
    /// Check the prepared query and report its step count and output headings.
    ///
    /// # Errors
    ///
    /// Return the first fault and the number of steps typed before the refusal.
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal>;
}
