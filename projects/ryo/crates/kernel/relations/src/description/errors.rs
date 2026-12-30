//! Errors returned by structural description conversions.

/// Error returned when an operator spelling does not belong to [`super::schema::FlowOperator`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("unknown flow operator spelling")]
pub struct UnknownFlowOperator;
