//! Keep a recorder and its chosen statement builder for repeated query checks.

use crate::typing::concepts::statement_typing::interface::StatementTypingServicePort;
use crate::typing_sessions::interface::TypingSessionsServicePort;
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

impl<I, F, S> TypingSessionsServicePort for TypingSessionsService<I, F>
where
    I: Instruments,
    F: Fn(I) -> S + Send + Sync,
    S: StatementTypingServicePort,
{
    type Instruments = I;

    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }

    fn session(&self) -> impl StatementTypingServicePort {
        let point = concat!(module_path!(), stringify!(::), stringify!(session)).into();
        self.instruments
            .measure(point, || (self.statements)(self.instruments.clone()))
    }
}
