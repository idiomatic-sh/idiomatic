//! Construct a session owner without copying its recorder.
use super::service::{TypingSessionsEnv, TypingSessionsService};
use crate::typing_sessions::interface::TypingSessionsServicePort;
use instrumentation::Instruments;

/// Retain the selected statement constructor and the original recorder.
pub(crate) fn new<I, F>(
    instruments: I,
    statements: F,
) -> impl TypingSessionsServicePort<Instruments = I>
where
    I: Instruments,
    F: for<'i> TypingSessionsEnv<'i, I>,
{
    TypingSessionsService::new(instruments, statements)
}
