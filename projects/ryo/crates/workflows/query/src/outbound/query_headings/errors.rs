//! Errors returned by the `query_headings` port.

use super::types::Message;

/// Why ordered projection headings could not be resolved for a query.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum QueryHeadingsError {
    /// The query root contained only whitespace and no executable projection.
    #[error("query is blank")]
    BlankQuery,
    /// Validation refused the query before projection headings could be resolved.
    #[error("{reason}")]
    Refused {
        /// First typed refusal diagnostic text.
        reason: Message,
    },
}
