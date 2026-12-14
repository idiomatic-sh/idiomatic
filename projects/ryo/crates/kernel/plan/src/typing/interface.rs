//! Typing interface run by `Lower::judge`.

use crate::typing::types::{LocatedFault, TypedQuery};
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
    /// Share the caller's instrumentation across all checks in the session.
    fn session(&self) -> impl StatementTypingServicePort;
}

/// Check the program in declaration order against prepared catalog and vocabulary data.
pub trait StatementTypingServicePort {
    /// Extend the state with every valid step and validate the output headings.
    ///
    /// # Errors
    ///
    /// Return the first invalid statement or output with its source location.
    fn run_typing(
        &self,
        state: &mut crate::typing::types::TypingState<'_>,
    ) -> Result<TypedQuery, Box<LocatedFault>>;
}
