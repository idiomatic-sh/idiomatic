//! Errors returned by SDK lint queries and glob pattern schemas.

use super::types::{Message, Port, ReadFailure, RuleId};
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_ryoql::check::types::RefusedQuery;
use ryo_table::table::types::Count;
use std::path::PathBuf;

/// Refusal returned when a glob pattern is empty or malformed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid glob `{pattern}`: {reason}")]
pub struct PathGlobsError {
    /// Raw pattern text supplied by the caller.
    pub pattern: Message,
    /// Diagnostic reason explaining why the pattern was refused.
    pub reason: Message,
}

/// Why a lint query request was refused or failed during execution.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LintError {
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
        reason: Message,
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
        what: Port,
        /// Original failure diagnostic.
        reason: ReadFailure,
    },
    /// Language or admission setup refusal.
    #[error("{reason}")]
    Language {
        /// Diagnostic text.
        reason: Message,
    },
    /// The run outgrew its resident-memory budget.
    #[error("the run holds {used} bytes and the budget is {budget}")]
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
        reason: Message,
    },
    /// A filesystem path is not valid UTF-8 text.
    #[error("path `{}` is not valid UTF-8 text", path.display())]
    PathNotText {
        /// Offending path.
        path: PathBuf,
    },
    /// A query was refused during heading or lowering checks.
    #[error("{reason}")]
    Query {
        /// Diagnostic text.
        reason: Message,
    },
    /// Refusal attribution supplied a source span for a refused rule query.
    #[error("rule `{id}`: {}", error.message)]
    Rule {
        /// Rule identifier.
        id: RuleId,
        /// Spanned refusal.
        error: Box<RefusedQuery>,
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
        reason: Message,
    },
}

impl From<CoreQueryError> for LintError {
    fn from(error: CoreQueryError) -> Self {
        match error {
            CoreQueryError::DuplicateHostRelation { name } => Self::DuplicateHostRelation { name },
            CoreQueryError::Execution { reason } => Self::Execution {
                reason: Message::from(reason),
            },
            CoreQueryError::HostCellKind {
                relation,
                row,
                column,
                expected,
            } => Self::HostCellKind {
                relation,
                row,
                column,
                expected,
            },
            CoreQueryError::HostRowWidth {
                relation,
                row,
                expected,
                given,
            } => Self::HostRowWidth {
                relation,
                row,
                expected,
                given,
            },
            CoreQueryError::Io { what, reason } => Self::Io {
                what: Port::from(what),
                reason: ReadFailure::from(reason),
            },
            CoreQueryError::Language { reason } => Self::Language {
                reason: Message::from(reason),
            },
            CoreQueryError::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            } => Self::MemoryBudgetExceeded {
                used,
                budget,
                plans: plans.into_iter().map(RuleId::from).collect(),
            },
            CoreQueryError::MissingParameter { id } => Self::MissingParameter {
                id: RuleId::from(id),
            },
            CoreQueryError::ObservationBindings { reason } => Self::ObservationBindings {
                reason: Message::from(reason),
            },
            CoreQueryError::PathNotText { path } => Self::PathNotText { path },
            CoreQueryError::Query { reason } => Self::Query {
                reason: Message::from(reason),
            },
            CoreQueryError::Rule { id, error } => Self::Rule {
                id: RuleId::from(id),
                error: Box::new(error),
            },
            CoreQueryError::SourceLanguage { name } => Self::SourceLanguage { name },
            CoreQueryError::Unrunnable { id, reason } => Self::Unrunnable {
                id: RuleId::from(id),
                reason: Message::from(reason),
            },
        }
    }
}
