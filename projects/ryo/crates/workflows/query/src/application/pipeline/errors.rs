//! Failures returned per request slot by [`super::interface::PipelineServicePort`].

use super::types::Port;
use crate::domain::admit::types::HostRowNumber;
use crate::outbound::corpus::types::ReadFailure;
use crate::outbound::query_headings::types::Message;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_ryoql::check::types::RefusedQuery;
use ryo_table::table::types::Count;
use std::path::PathBuf;

/// Why a single request slot was refused during pipeline execution.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PipelineError {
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
    /// A filesystem path could not be represented as UTF-8 text.
    #[error("path `{}` is not valid UTF-8 text", path.display())]
    PathNotText {
        /// Offending filesystem path.
        path: PathBuf,
    },
    /// A refused rule query attributed with a source span through `RefusalOutboundPort`.
    #[error("rule `{id}`: {}", error.message)]
    Rule {
        /// Rule identifier.
        id: RuleId,
        /// Spanned refusal.
        error: RefusedQuery,
    },
    /// The requested source language is not linked.
    #[error("unknown source language `{}`", name.as_ref())]
    SourceLanguage {
        /// Requested language name.
        name: LanguageName,
    },
    /// A rule could not run and no span was attributed.
    #[error("rule `{id}`: {reason}")]
    Unrunnable {
        /// Rule identifier.
        id: RuleId,
        /// Diagnostic text.
        reason: Message,
    },
}
