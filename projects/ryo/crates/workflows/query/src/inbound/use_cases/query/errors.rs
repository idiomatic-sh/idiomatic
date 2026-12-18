//! Failures returned by [`super::interface::QueryUseCase`].

use super::constants::MISSING_PARAMETER_MESSAGE;
use super::types::{FailedPort, RuleIdList};
use crate::application::pipeline::errors::PipelineError;
use crate::domain::decode::types::QueryPlurality;
use crate::outbound::memory::errors::MemoryError;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_ryoql::check::types::RefusedQuery;
use ryo_table::table::types::Count;
use std::path::PathBuf;

/// Why a query or tabular rows request was refused or failed during execution.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    /// Two host relations share a name.
    #[error("duplicate host relation `{}`", name.as_ref())]
    DuplicateHostRelation {
        /// Duplicated relation name.
        name: HostRelationName,
    },
    /// Execution failed in the engine, cache, or scheduler.
    #[error("{reason}")]
    Execution {
        /// Failure diagnostic text.
        reason: String,
    },
    /// A host cell has the wrong kind.
    #[error(
        "host relation `{}` row {row} column `{}` expects {expected:?}",
        relation.as_ref(),
        column.as_ref()
    )]
    HostCellKind {
        /// Relation name.
        relation: HostRelationName,
        /// Zero-based row ordinal.
        row: usize,
        /// Column name.
        column: HostColumnName,
        /// Expected host kind.
        expected: HostKind,
    },
    /// A host row has the wrong cell count.
    #[error(
        "host relation `{}` row {row} has {} cells, expected {}",
        relation.as_ref(),
        usize::from(*given),
        usize::from(*expected)
    )]
    HostRowWidth {
        /// Relation name.
        relation: HostRelationName,
        /// Zero-based row ordinal.
        row: usize,
        /// Expected column count.
        expected: Count,
        /// Supplied cell count.
        given: Count,
    },
    /// An outbound port failed; the port is named.
    #[error("{what}: {reason}")]
    Io {
        /// Port that failed.
        what: FailedPort,
        /// Original failure diagnostic.
        reason: String,
    },
    /// Language or admission setup refusal reported during tabular row execution.
    #[error("{reason}")]
    Language {
        /// Diagnostic text.
        reason: String,
    },
    /// The run outgrew its resident-memory budget.
    #[error(
        "the run holds {used} bytes and the budget is {budget}, in the rules {}",
        RuleIdList(plans)
    )]
    MemoryBudgetExceeded {
        /// Measured resident memory in bytes.
        used: u64,
        /// Configured budget in bytes.
        budget: u64,
        /// Rule identifiers running when exceeded.
        plans: Vec<RuleId>,
    },
    /// A rule lacks a required parameter.
    #[error("rule `{id}`: missing parameter")]
    MissingParameter {
        /// Rule identifier.
        id: RuleId,
    },
    /// Observation bindings are invalid or incompatible.
    #[error("{reason}")]
    ObservationBindings {
        /// Diagnostic text.
        reason: String,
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
        /// Diagnostic text (prefixed with the rule identifier when several queries were run).
        reason: String,
    },
    /// Refusal attribution supplied a source span for a refused rule query.
    #[error("rule `{id}`: {}", error.message)]
    Rule {
        /// Rule identifier.
        id: RuleId,
        /// Spanned refusal.
        error: RefusedQuery,
    },
    /// The named source language is not linked.
    #[error("unknown source language `{}`", name.as_ref())]
    SourceLanguage {
        /// Requested language name.
        name: LanguageName,
    },
    /// A rule cannot run and no span was attributed.
    #[error("rule `{id}`: {reason}")]
    Unrunnable {
        /// Rule identifier.
        id: RuleId,
        /// Diagnostic text.
        reason: String,
    },
}

impl QueryError {
    /// Maps an internal [`PipelineError`] for tabular `rows` execution using `plurality`.
    #[must_use = "propagate the mapped QueryError to the caller"]
    pub(crate) fn from_rows_pipeline(error: PipelineError, plurality: QueryPlurality) -> Self {
        match error {
            PipelineError::Rule { id, error: refused } => {
                let reason = match plurality {
                    QueryPlurality::One => String::from(refused.message),
                    QueryPlurality::Several => format!("rule `{id}`: {}", refused.message),
                };
                Self::Query { reason }
            }
            PipelineError::MissingParameter { id } => {
                let reason = match plurality {
                    QueryPlurality::One => MISSING_PARAMETER_MESSAGE.to_owned(),
                    QueryPlurality::Several => format!("rule `{id}`: missing parameter"),
                };
                Self::Query { reason }
            }
            PipelineError::Execution { reason } => Self::Execution {
                reason: reason.as_ref().to_owned(),
            },
            PipelineError::Io { what, reason } => Self::Io {
                what: FailedPort::from(what),
                reason: String::from(reason),
            },
            PipelineError::PathNotText { path } => Self::PathNotText { path },
            other @ (PipelineError::DuplicateHostRelation { .. }
            | PipelineError::HostCellKind { .. }
            | PipelineError::HostRowWidth { .. }
            | PipelineError::ObservationBindings { .. }
            | PipelineError::SourceLanguage { .. }
            | PipelineError::Unrunnable { .. }) => Self::Language {
                reason: other.to_string(),
            },
        }
    }
}

impl From<PipelineError> for QueryError {
    fn from(error: PipelineError) -> Self {
        match error {
            PipelineError::DuplicateHostRelation { name } => Self::DuplicateHostRelation { name },
            PipelineError::Execution { reason } => Self::Execution {
                reason: reason.as_ref().to_owned(),
            },
            PipelineError::HostCellKind {
                relation,
                row,
                column,
                expected,
            } => Self::HostCellKind {
                relation,
                row: usize::from(row),
                column,
                expected,
            },
            PipelineError::HostRowWidth {
                relation,
                row,
                expected,
                given,
            } => Self::HostRowWidth {
                relation,
                row: usize::from(row),
                expected,
                given,
            },
            PipelineError::Io { what, reason } => Self::Io {
                what: FailedPort::from(what),
                reason: String::from(reason),
            },
            PipelineError::MissingParameter { id } => Self::MissingParameter { id },
            PipelineError::ObservationBindings { reason } => Self::ObservationBindings {
                reason: reason.as_ref().to_owned(),
            },
            PipelineError::PathNotText { path } => Self::PathNotText { path },
            PipelineError::Rule { id, error } => Self::Rule { id, error },
            PipelineError::SourceLanguage { name } => Self::SourceLanguage { name },
            PipelineError::Unrunnable { id, reason } => Self::Unrunnable {
                id,
                reason: reason.as_ref().to_owned(),
            },
        }
    }
}

impl From<MemoryError> for QueryError {
    fn from(error: MemoryError) -> Self {
        Self::Io {
            what: FailedPort::Memory,
            reason: error.to_string(),
        }
    }
}
