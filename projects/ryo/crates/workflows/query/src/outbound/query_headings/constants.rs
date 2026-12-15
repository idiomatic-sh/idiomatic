//! Measuring-vocabulary literals for the `query_headings` port.

/// Measuring point recorded around [`super::interface::QueryHeadingsOutboundPort::headings`].
pub(crate) const QUERY_HEADINGS_RESOLVE_POINT: &[u8] = b"query_headings.resolve";

/// Count name reporting how many headings were resolved.
pub(crate) const QUERY_HEADINGS_HEADINGS_COUNT: &[u8] = b"headings";

/// Outcome recorded when projection headings were resolved.
pub(crate) const QUERY_HEADINGS_RESOLVED_OUTCOME: &[u8] = b"resolved";

/// Outcome recorded when the query was refused before headings could be resolved.
pub(crate) const QUERY_HEADINGS_REFUSED_OUTCOME: &[u8] = b"refused";
