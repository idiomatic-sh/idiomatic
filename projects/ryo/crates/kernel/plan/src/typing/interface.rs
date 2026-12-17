//! Typed checks run by `LowerServicePort::judge`.

use crate::typing::types::{LocatedFault, TypedQuery};
use ryo_ryoql::check::types::CheckedQuery;

/// Runs typed validation over a [`CheckedQuery`] without building an execution plan.
pub trait TypingServicePort: Send + Sync {
    /// Validate column kinds, scopes, closed vocabularies, and literal regexes in `query`.
    ///
    /// # Errors
    ///
    /// Returns [`LocatedFault`] when any relation, column, vocabulary word, or operator argument
    /// fails typed validation.
    fn check(&self, query: &CheckedQuery) -> Result<TypedQuery, Box<LocatedFault>>;
}
