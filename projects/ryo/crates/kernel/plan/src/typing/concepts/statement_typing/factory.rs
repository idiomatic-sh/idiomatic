//! Construct the statement checker behind its contract.
use super::service::StatementTypingService;
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::checks::interface::ChecksServicePort;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing_sessions::interface::StatementTypingServicePort;
use instrumentation::Instruments;

/// Bind the checks for the statement kinds and final output.
pub(crate) fn new(
    instruments: &impl Instruments,
    selects: impl SelectServicePort,
    calls: impl CallsServicePort,
    checks: impl ChecksServicePort,
) -> impl StatementTypingServicePort {
    StatementTypingService::new(instruments, selects, calls, checks)
}
