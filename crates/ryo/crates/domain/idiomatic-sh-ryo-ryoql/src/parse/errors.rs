//! Rule admission failures.

/// An admission request supplied a rule without any query text.
#[derive(Debug, thiserror::Error)]
#[error("no query")]
pub(super) struct MissingRule;
