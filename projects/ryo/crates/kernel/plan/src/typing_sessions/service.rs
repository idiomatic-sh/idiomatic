//! Keep a recorder and its chosen statement builder for repeated query checks.

use crate::typing_sessions::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use instrumentation::Instruments;

/// Bind each fresh statement check to the same recorder as the enclosing query.
pub(super) struct TypingSessionsService<I, F> {
    /// Recorder shared with the parent query checker.
    instruments: I,
    /// Caller-selected constructor for the borrowed statement checks.
    statements: F,
}

impl<I: Instruments, F> TypingSessionsService<I, F> {
    /// Keep both collaborators for the full life of the checker.
    pub(super) const fn new(instruments: I, statements: F) -> Self {
        Self {
            instruments,
            statements,
        }
    }
}

impl<I, F> TypingSessionsServicePort for TypingSessionsService<I, F>
where
    I: Instruments,
    F: for<'i> TypingSessionsEnv<'i, I>,
{
    type Instruments = I;

    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }

    fn session(&self) -> impl StatementTypingServicePort {
        let point = concat!(module_path!(), stringify!(::), stringify!(session)).into();
        self.instruments
            .measure(point, || (self.statements)(self.instruments()))
    }
}

/// Determine the chosen session's checker type for each possible recorder borrow.
pub(crate) trait TypingSessionsEnv<'i, I: Instruments>:
    Send + Sync + Fn(&'i I) -> Self::Checker
{
    /// Checker borrowing the recorder for this query.
    type Checker: StatementTypingServicePort;
}

impl<'i, I, F, S> TypingSessionsEnv<'i, I> for F
where
    I: Instruments,
    F: Fn(&'i I) -> S + Send + Sync,
    S: StatementTypingServicePort,
{
    type Checker = S;
}
