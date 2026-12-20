//! Errors returned by SDK tabular query runs, worker pool validation, and language registration.

use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::FixedWord;
use ryo_plan::lower::schema::RuleId as CoreRuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::types::{FailedPort, QueryDiagnostic};
use ryo_relations::description::types::{LanguageName, RelationName};
use std::path::PathBuf;

/// Failure returned when verifying or initializing a [`super::types::WorkerPool`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{reason}")]
pub struct SchedulerError {
    /// Diagnostic wording explaining why the worker pool is unavailable.
    pub reason: QueryDiagnostic,
}

/// A language registration violated a naming, schema or capacity constraint.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationError {
    /// A provider declared an empty fixed name (word 0 is reserved for empty spelling).
    #[error("the fixed name at place {} is the empty text", u32::from(*.place))]
    EmptyFixedName {
        /// Place of the empty fixed name.
        place: FixedWord,
    },
    /// A provider declared the same fixed name twice.
    #[error(
        "the fixed name at place {} is stated before, at place {}",
        u32::from(*.again),
        u32::from(*.first)
    )]
    DuplicateFixedName {
        /// First place where the name appeared.
        first: FixedWord,
        /// Duplicate place where the name appeared again.
        again: FixedWord,
    },
    /// A language with the same [`LanguageName`] was already registered.
    #[error("duplicate language registration `{}`", .name.as_ref())]
    DuplicateLanguage {
        /// Conflicting language name.
        name: LanguageName,
    },
    /// Two registered languages declared the same named file relation with incompatible columns.
    #[error(
        "conflicting named relation `{}` between `{}` and `{}`",
        .relation.as_ref(),
        .existing_language.as_ref(),
        .conflicting_language.as_ref()
    )]
    ConflictingNamedRelation {
        /// Conflicting named relation identifier.
        relation: RelationName,
        /// Earlier language that declared the relation.
        existing_language: LanguageName,
        /// Newly registered language with an incompatible column schema.
        conflicting_language: LanguageName,
    },
    /// The next zero-based language ordinal exceeds `u32::MAX`.
    #[error("language registration capacity exceeded")]
    CapacityExceeded,
}

impl From<FixedNamesError> for RegistrationError {
    fn from(error: FixedNamesError) -> Self {
        match error {
            FixedNamesError::CapacityExceeded => Self::CapacityExceeded,
            FixedNamesError::Empty { place } => Self::EmptyFixedName { place },
            FixedNamesError::Twice { first, again } => Self::DuplicateFixedName { first, again },
        }
    }
}

/// Why a tabular query run was refused or failed during execution.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// Execution failed in the engine, cache, or scheduler.
    #[error("{reason}")]
    Execution {
        /// Failure diagnostic text.
        reason: QueryDiagnostic,
    },
    /// An outbound port failed; the port is named.
    #[error("{what}: {reason}")]
    Io {
        /// Port that failed.
        what: FailedPort,
        /// Original failure diagnostic.
        reason: QueryDiagnostic,
    },
    /// Language or admission setup refusal reported during tabular row execution.
    #[error("{reason}")]
    Language {
        /// Diagnostic text.
        reason: QueryDiagnostic,
    },
    /// The run outgrew its resident-memory budget.
    #[error("the run holds {used} bytes and the budget is {budget}")]
    MemoryBudgetExceeded {
        /// Measured resident memory in bytes.
        used: u64,
        /// Configured budget in bytes.
        budget: u64,
        /// Rule identifiers running when exceeded.
        plans: Vec<CoreRuleId>,
    },
    /// A filesystem path is not valid UTF-8 text.
    #[error("path `{}` is not valid UTF-8 text", path.display())]
    PathNotText {
        /// Offending path.
        path: PathBuf,
    },
    /// A query was refused during heading check or rows-mode rule lowering.
    #[error("{reason}")]
    Query {
        /// Diagnostic text.
        reason: QueryDiagnostic,
    },
}

impl From<CoreQueryError> for RunError {
    fn from(error: CoreQueryError) -> Self {
        match error {
            CoreQueryError::Execution { reason } => Self::Execution {
                reason: QueryDiagnostic::from(reason),
            },
            CoreQueryError::Io { what, reason } => Self::Io {
                what,
                reason: QueryDiagnostic::from(reason),
            },
            CoreQueryError::Language { reason } => Self::Language {
                reason: QueryDiagnostic::from(reason),
            },
            CoreQueryError::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            } => Self::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            },
            CoreQueryError::PathNotText { path } => Self::PathNotText { path },
            CoreQueryError::Query { reason } | CoreQueryError::Unrunnable { reason, .. } => {
                Self::Query {
                    reason: QueryDiagnostic::from(reason),
                }
            }
            other @ (CoreQueryError::MissingParameter { .. } | CoreQueryError::Rule { .. }) => {
                Self::Query {
                    reason: QueryDiagnostic::from(other.to_string()),
                }
            }
            other @ (CoreQueryError::DuplicateHostRelation { .. }
            | CoreQueryError::HostCellKind { .. }
            | CoreQueryError::HostRowWidth { .. }
            | CoreQueryError::ObservationBindings { .. }
            | CoreQueryError::SourceLanguage { .. }) => Self::Language {
                reason: QueryDiagnostic::from(other.to_string()),
            },
        }
    }
}
