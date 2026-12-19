//! The `terminal_flow` concept's interface.

use crate::domain::terminal_flow::types::{Returns, TerminalOutcome};

/// The `terminal_flow` concept interface.
pub(crate) trait TerminalFlowServicePort {
    /// Check whether a terminal summary includes a return path.
    fn has_return(&self, value: TerminalOutcome) -> Returns;

    /// Compose sequential statement outcomes from left to right.
    fn and_then(&self, left: TerminalOutcome, right: TerminalOutcome) -> TerminalOutcome;

    /// Join outcomes from alternate branches.
    fn branch(&self, left: TerminalOutcome, right: TerminalOutcome) -> TerminalOutcome;
}
