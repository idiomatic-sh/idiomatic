//! What the `query_headings` port asks when resolving ordered `query run` column headings.

use super::errors::HeadingError;
use super::types::Heading;
use ryo_ryoql::RyoQlQuery;

/// Resolves ordered projection column headings for a RyoQL query even when a table has zero rows.
pub trait QueryHeadingsPort: Send + Sync {
    /// Validates `query` and returns its ordered projection headings.
    ///
    /// # Errors
    ///
    /// Returns [`HeadingError::BlankQuery`] when the query is blank or [`HeadingError::Refused`]
    /// when validation refuses the query.
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, HeadingError>;
}
