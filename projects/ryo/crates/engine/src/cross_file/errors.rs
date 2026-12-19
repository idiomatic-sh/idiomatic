//! Phase-wide error type returned by cross-file evaluation.

use ryo_language::author::types::ToolMessage;
use thiserror::Error;

/// Why the whole cross-file run failed (a rule's own refusal is reported in `RuleAnswer::Refused`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Error)]
pub enum CrossFileError {
    /// A worker running cross-file jobs failed.
    #[error("cross-file workers failed")]
    WorkersFailed,
    /// Carries the original resident-memory read error to the caller.
    #[error("{}", .0.as_ref())]
    MemoryRead(ToolMessage),
}
