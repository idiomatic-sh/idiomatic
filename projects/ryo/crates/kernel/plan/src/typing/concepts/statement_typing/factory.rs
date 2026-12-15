//! Construct the statement checker behind its contract.

use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::checks::interface::ChecksServicePort;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing_sessions::interface::StatementTypingServicePort;

/// Bind the checks for the statement kinds and final output.
pub(crate) fn new(
    instruments: &impl instrumentation::Instruments,
    selects: impl SelectServicePort,
    calls: impl CallsServicePort,
    checks: impl ChecksServicePort,
) -> impl StatementTypingServicePort {
    super::service::StatementTypingService::new(instruments, selects, calls, checks)
}
