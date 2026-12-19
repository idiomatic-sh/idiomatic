//! Errors returned by SDK findings cache stores.

use super::types::CacheBuildStatus;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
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

impl CacheError {
    /// Promotes an [`Self::Io`] failure to [`Self::Unidentified`] when the store's build identity
    /// was statically configured as unavailable.
    pub(super) fn for_build_status(self, status: CacheBuildStatus) -> Self {
        match (status, self) {
            (CacheBuildStatus::Unavailable, Self::Io { reason }) => Self::Unidentified { reason },
            (_, other) => other,
        }
    }

    /// Converts any cache failure into [`Self::Unidentified`] when probing build identity.
    pub(super) fn into_unidentified(self) -> Self {
        match self {
            Self::Io { reason } | Self::Unidentified { reason } => Self::Unidentified { reason },
        }
    }
}

impl From<CoreQueryError> for CacheError {
    fn from(error: CoreQueryError) -> Self {
        let reason = match error {
            CoreQueryError::Io { reason, .. } | CoreQueryError::Execution { reason } => {
                QueryDiagnostic::from(reason)
            }
            other @ (CoreQueryError::DuplicateHostRelation { .. }
            | CoreQueryError::HostCellKind { .. }
            | CoreQueryError::HostRowWidth { .. }
            | CoreQueryError::Language { .. }
            | CoreQueryError::MemoryBudgetExceeded { .. }
            | CoreQueryError::MissingParameter { .. }
            | CoreQueryError::ObservationBindings { .. }
            | CoreQueryError::PathNotText { .. }
            | CoreQueryError::Query { .. }
            | CoreQueryError::Rule { .. }
            | CoreQueryError::SourceLanguage { .. }
            | CoreQueryError::Unrunnable { .. }) => QueryDiagnostic::from(other.to_string()),
        };
        Self::Io { reason }
    }
}
