//! What the `query_headings` port asks when resolving ordered `query run` column headings.

use super::errors::QueryHeadingsError;
use super::types::Heading;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Resolves ordered projection column headings for a RyoQL query even when a table has zero rows.
pub(crate) trait QueryHeadingsOutboundPort: Send + Sync {
    /// Validates `query` and returns its ordered projection headings.
    ///
    /// # Errors
    ///
    /// Returns [`QueryHeadingsError::BlankQuery`] when the query is blank or [`QueryHeadingsError::Refused`]
    /// when validation refuses the query.
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError>;
}
