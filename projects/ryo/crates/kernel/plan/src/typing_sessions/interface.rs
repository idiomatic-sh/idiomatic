//! Session contracts for the owner of a borrowed statement checker.

use crate::typing::types::{PreparedTyping, TypedQuery, TypingRefusal};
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

/// Check the program in declaration order against prepared catalog and vocabulary data.
pub trait StatementTypingServicePort {
    /// Check the prepared query and report its step count and output headings.
    ///
    /// # Errors
    ///
    /// Return the first fault and the number of steps typed before the refusal.
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal>;
}

/// A statement constructor whose output lifetime follows the recorder borrow.
pub(crate) trait StatementBuilderServicePort<'i, I: Instruments>:
    Fn(&'i I) -> Self::Checker
{
    /// Checker borrowing the recorder for this query.
    type Checker: StatementTypingServicePort;
}
