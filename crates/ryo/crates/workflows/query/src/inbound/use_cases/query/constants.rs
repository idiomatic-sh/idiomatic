//! Stable measuring-point and outcome literals for the `query` use case.

/// Measuring point covering one `QueryUseCase::query` call.
pub(super) const POINT_QUERY_CALL: &[u8] = b"query.call";

/// Outcome recorded when a `query` call completes cleanly.
pub(super) const OUTCOME_COMPLETED: &[u8] = b"completed";
