//! Construct a session owner without copying its recorder.
use super::interface::StatementBuilderServicePort;
use crate::typing_sessions::interface::TypingSessionsServicePort;
use instrumentation::Instruments;

/// Retain the selected statement constructor and the original recorder.
pub(crate) fn new<I>(
    instruments: I,
    statements: impl for<'i> StatementBuilderServicePort<'i, I> + Send + Sync,
) -> impl TypingSessionsServicePort<Instruments = I>
where
    I: Instruments,
{
    super::service::TypingSessionsService::new(instruments, statements)
}
