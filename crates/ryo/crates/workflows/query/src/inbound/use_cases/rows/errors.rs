//! Failures returned by [`super::interface::RowsUseCase::rows`].

use super::constants::MISSING_PARAMETER_MESSAGE;
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::types::Port;
use crate::domain::decode::types::QueryPlurality;
use crate::outbound::corpus::types::{FileSize, ReadFailure};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::query_headings::types::Message;
use ryo_plan::RuleId;
use std::path::PathBuf;

/// The seven constructed `query run` failures.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RowsError {
    /// The run failed while evaluating.
    #[error("{reason}")]
    Evaluate {
        /// Diagnostic text.
        reason: Message,
    },
    /// An outbound port failed; the port is named.
    #[error("{what}: {reason}")]
    Io {
        /// Port that failed.
        what: Port,
        /// Original failure text.
        reason: ReadFailure,
    },
    /// Any other refusal from language or admission setup.
    #[error("{reason}")]
    Language {
        /// Diagnostic text.
        reason: Message,
    },
    /// The run outgrew its resident-memory budget.
    #[error(
        "the run holds {used} bytes and the budget is {budget}, in the rules {}",
        format_rule_ids(plans)
    )]
    MemoryBudgetExceeded {
        /// Measured resident memory.
        used: MemoryBytes,
        /// Captured run memory budget.
        budget: MemoryBytes,
        /// Rule identifiers running when exceeded.
        plans: Vec<RuleId>,
    },
    /// The repository root path is not valid UTF-8 text.
    #[error("path `{}` is not valid UTF-8 text", path.display())]
    PathNotText {
        /// Offending root path.
        path: PathBuf,
    },
    /// A query was refused during heading check or rule lowering.
    #[error("{reason}")]
    Query {
        /// Diagnostic text (prefixed with the rule identifier when several queries were run).
        reason: Message,
    },
    /// The repository or a file exceeded the size budget.
    #[error("size {size} bytes exceeds budget {budget} bytes")]
    TooLarge {
        /// Observed size.
        size: FileSize,
        /// Permitted budget.
        budget: FileSize,
    },
}

/// Joins rule identifiers with `", "` for budget-refusal display.
fn format_rule_ids(plans: &[RuleId]) -> String {
    plans
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl RowsError {
    /// Maps a [`PipelineError`] to a [`RowsError`] using the original [`QueryPlurality`].
    #[must_use = "propagate the mapped RowsError to the caller"]
    pub(crate) fn from_pipeline(error: PipelineError, plurality: QueryPlurality) -> Self {
        match error {
            PipelineError::Rule { id, error: refused } => {
                let reason = match plurality {
                    QueryPlurality::One => Message::from(String::from(refused.message)),
                    QueryPlurality::Several => {
                        Message::from(format!("rule `{id}`: {}", refused.message))
                    }
                };
                Self::Query { reason }
            }
            PipelineError::MissingParameter { id } => {
                let reason = match plurality {
                    QueryPlurality::One => Message::from(MISSING_PARAMETER_MESSAGE),
                    QueryPlurality::Several => {
                        Message::from(format!("rule `{id}`: missing parameter"))
                    }
                };
                Self::Query { reason }
            }
            PipelineError::Execution { reason }
            | PipelineError::ObservationExecution { reason } => Self::Evaluate { reason },
            PipelineError::Io { what, reason } => Self::Io { what, reason },
            PipelineError::PathNotText { path } => Self::PathNotText { path },
            PipelineError::TooLarge { size, budget } => Self::TooLarge { size, budget },
            PipelineError::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            } => Self::MemoryBudgetExceeded {
                used,
                budget,
                plans,
            },
            other @ (PipelineError::DuplicateHostRelation { .. }
            | PipelineError::HostCellKind { .. }
            | PipelineError::HostRowWidth { .. }
            | PipelineError::ObservationBindings { .. }
            | PipelineError::ProjectPath { .. }
            | PipelineError::Provider { .. }
            | PipelineError::SourceLanguage { .. }
            | PipelineError::Unrunnable { .. }) => Self::Language {
                reason: Message::from(other.to_string()),
            },
        }
    }
}
