//! Failures returned per request slot by [`super::interface::QueryUseCase`].

use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::types::Port;
use crate::domain::admit::types::HostRowNumber;
use crate::outbound::corpus::types::{FileSize, ReadFailure};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::query_headings::types::Message;
use ryo_engine::ProviderFault;
use ryo_language::FilePath;
use ryo_plan::lower::types::RuleId;
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_ryoql::RefusedQuery;
use ryo_table::table::types::Count;
use std::path::PathBuf;

/// Why a single request in a `query` call was refused; other requests in the batch still answer.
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
        row: HostRowNumber,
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
        row: HostRowNumber,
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
    /// The run outgrew its memory budget.
    #[error("memory budget exceeded: {used} bytes used, budget {budget} bytes")]
    MemoryBudgetExceeded {
        /// Measured resident memory.
        used: MemoryBytes,
        /// Configured budget.
        budget: MemoryBytes,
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
    /// An observation failed during execution.
    #[error("{reason}")]
    ObservationExecution {
        /// Diagnostic text.
        reason: Message,
    },
    /// A filesystem path is not valid UTF-8 text.
    #[error("path `{}` is not valid UTF-8 text", path.display())]
    PathNotText {
        /// Offending path.
        path: PathBuf,
    },
    /// A project path is not usable.
    #[error("unusable project path `{}`", path.as_ref())]
    ProjectPath {
        /// Offending path.
        path: FilePath,
    },
    /// A language provider failed.
    #[error("language provider `{}` fault: {code}", provider.as_ref())]
    Provider {
        /// Producing language name.
        provider: LanguageName,
        /// Provider fault code.
        code: ProviderFault,
    },
    /// Refusal port attributed a source span to the refused rule query.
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
    /// A file or repository exceeded the size budget.
    #[error("size {size} bytes exceeds budget {budget} bytes")]
    TooLarge {
        /// Observed byte size.
        size: FileSize,
        /// Permitted byte budget.
        budget: FileSize,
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

impl From<PipelineError> for QueryError {
    fn from(value: PipelineError) -> Self {
        match value {
            PipelineError::DuplicateHostRelation { name } => Self::DuplicateHostRelation { name },
            PipelineError::Execution { reason } => Self::Execution { reason },
            PipelineError::HostCellKind {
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
            PipelineError::HostRowWidth {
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
            PipelineError::Io { what, reason } => Self::Io { what, reason },
            PipelineError::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            } => Self::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            },
            PipelineError::MissingParameter { id } => Self::MissingParameter { id },
            PipelineError::ObservationBindings { reason } => Self::ObservationBindings { reason },
            PipelineError::ObservationExecution { reason } => Self::ObservationExecution { reason },
            PipelineError::PathNotText { path } => Self::PathNotText { path },
            PipelineError::ProjectPath { path } => Self::ProjectPath { path },
            PipelineError::Provider { provider, code } => Self::Provider { provider, code },
            PipelineError::Rule { id, error } => Self::Rule { id, error },
            PipelineError::SourceLanguage { name } => Self::SourceLanguage { name },
            PipelineError::TooLarge { size, budget } => Self::TooLarge { size, budget },
            PipelineError::Unrunnable { id, reason } => Self::Unrunnable { id, reason },
        }
    }
}
