//! Errors returned by the `query_headings` port.

/// Why ordered projection headings could not be resolved for a query.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum QueryHeadingsError {
    /// The query root contained only whitespace and no executable projection.
    #[error("query is blank")]
    BlankQuery,
}
