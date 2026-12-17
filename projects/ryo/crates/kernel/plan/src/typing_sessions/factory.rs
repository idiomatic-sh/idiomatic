//! Construct a session owner without copying its recorder.
use super::service::TypingSessionsService;
use crate::typing::concepts::statement_typing::interface::StatementTypingServicePort;
use crate::typing_sessions::interface::TypingSessionsServicePort;
use instrumentation::Instruments;

/// Retain the selected statement constructor and the original recorder.
pub fn new<I, F, S>(
    instruments: I,
    statements: F,
) -> impl TypingSessionsServicePort<Instruments = I>
where
    I: Instruments,
    F: Fn(I) -> S + Send + Sync,
    S: StatementTypingServicePort,
{
    TypingSessionsService::new(instruments, statements)
}
