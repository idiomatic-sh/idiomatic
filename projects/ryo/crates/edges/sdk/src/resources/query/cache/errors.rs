//! Errors returned by SDK findings cache stores.

use ryo_query::inbound::use_cases::query::types::QueryDiagnostic;

/// Failure returned when reading or writing a findings cache store.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CacheError {
    /// Binary build identity could not be resolved for the persistent cache store.
    #[error("{reason}")]
    Unidentified {
        /// Diagnostic wording explaining why build identity was unavailable.
        reason: QueryDiagnostic,
    },
    /// Underlying filesystem or store I/O failure.
    #[error("{reason}")]
    Io {
        /// Diagnostic wording from the failing I/O operation.
        reason: QueryDiagnostic,
    },
}
