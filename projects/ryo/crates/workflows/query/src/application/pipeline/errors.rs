//! Failures returned per request slot by [`super::interface::PipelineServicePort`].

use super::types::Port;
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

/// Why a single request slot was refused during pipeline execution.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PipelineError {
    /// Two host relations in the same request share a name.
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
    /// A host cell's kind did not match its declared column kind.
    #[error(
        "host relation `{}` row {row} column `{}` expects {expected:?}",
        relation.as_ref(),
        column.as_ref()
    )]
    HostCellKind {
        /// Relation name.
        relation: HostRelationName,
        /// Zero-based row index.
        row: HostRowNumber,
        /// Column name.
        column: HostColumnName,
        /// Expected host kind.
        expected: HostKind,
    },
    /// A host row had the wrong cell count.
    #[error(
        "host relation `{}` row {row} has {} cells, expected {}",
        relation.as_ref(),
        usize::from(*given),
        usize::from(*expected)
    )]
    HostRowWidth {
        /// Relation name.
        relation: HostRelationName,
        /// Zero-based row index.
        row: HostRowNumber,
        /// Declared width.
        expected: Count,
        /// Supplied cell count.
        given: Count,
    },
    /// An outbound port failed.
    #[error("{what}: {reason}")]
    Io {
        /// Which port failed.
        what: Port,
        /// Failure wording.
        reason: ReadFailure,
    },
    /// The run exceeded its memory budget.
    #[error("memory budget exceeded: {used} bytes used, budget {budget} bytes")]
    MemoryBudgetExceeded {
        /// Resident bytes measured.
        used: MemoryBytes,
        /// Configured budget bytes.
        budget: MemoryBytes,
        /// Rule identifiers running when exceeded.
        plans: Vec<RuleId>,
    },
    /// A rule lacked a required parameter.
    #[error("rule `{id}`: missing parameter")]
    MissingParameter {
        /// Rule identifier.
        id: RuleId,
    },
    /// Observation bindings were incompatible or incomplete.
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
    /// A filesystem path could not be represented as UTF-8 text.
    #[error("path `{}` is not valid UTF-8 text", path.display())]
    PathNotText {
        /// Offending filesystem path.
        path: PathBuf,
    },
    /// A project path was not usable.
    #[error("unusable project path `{}`", path.as_ref())]
    ProjectPath {
        /// Offending repository-relative path.
        path: FilePath,
    },
    /// A language provider emitted an invalid fact or coordinate.
    #[error("language provider `{}` fault: {code}", provider.as_ref())]
    Provider {
        /// Producing language name.
        provider: LanguageName,
        /// Provider fault code.
        code: ProviderFault,
    },
    /// A refused rule query attributed with a source span through `RefusalOutboundPort`.
    #[error("rule `{id}`: {}", error.message)]
    Rule {
        /// Rule identifier.
        id: RuleId,
        /// Spanned query refusal.
        error: RefusedQuery,
    },
    /// The requested named source language is not linked.
    #[error("unknown source language `{}`", name.as_ref())]
    SourceLanguage {
        /// Requested language name.
        name: LanguageName,
    },
    /// A file or repository exceeded its size budget.
    #[error("size {size} bytes exceeds budget {budget} bytes")]
    TooLarge {
        /// Observed byte size.
        size: FileSize,
        /// Maximum permitted byte size.
        budget: FileSize,
    },
    /// A rule could not run and `RefusalOutboundPort` supplied no span.
    #[error("rule `{id}`: {reason}")]
    Unrunnable {
        /// Rule identifier.
        id: RuleId,
        /// Diagnostic wording.
        reason: Message,
    },
}
