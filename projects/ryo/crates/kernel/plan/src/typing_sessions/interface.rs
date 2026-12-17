//! Session contracts for the owner of a borrowed statement checker.

use crate::typing::concepts::statement_typing::interface::StatementTypingServicePort;
use instrumentation::Instruments;

/// Bind a fresh statement checker for a single query.
pub trait TypingSessionsServicePort: Send + Sync {
    /// Recorder shared by the outer query and its statement checks.
    type Instruments: Instruments;

    /// Borrow the same recorder that the session uses for nested checks.
    fn instruments(&self) -> &Self::Instruments;

    /// Bind all checks to the session's recorder.
    fn session(&self) -> impl StatementTypingServicePort;
}
