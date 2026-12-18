//! Failures detected during pure request admission.

use super::types::{HostRowNumber, HostText};
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_table::table::types::Count;

/// Why pure request admission refused a request before execution.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum AdmitError {
    /// Two host relations in the same request share a name.
    #[error("duplicate host relation `{}`", name.as_ref())]
    DuplicateHostRelation {
        /// Duplicated relation name.
        name: HostRelationName,
    },
    /// A host row had a different cell count than its declared columns.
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
    /// A host cell's kind did not match the declared column kind.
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
        /// Declared column name.
        column: HostColumnName,
        /// Expected column kind.
        expected: HostKind,
    },
    /// Observation producer/consumer compatibility failed.
    #[error("{reason}")]
    ObservationBindings {
        /// Diagnostic text naming the consumer and compatibility failure.
        reason: HostText,
    },
    /// Requested named source language is not linked.
    #[error("unknown source language `{}`", name.as_ref())]
    SourceLanguage {
        /// Requested language name.
        name: LanguageName,
    },
}
