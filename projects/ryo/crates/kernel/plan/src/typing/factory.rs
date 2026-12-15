//! Construct the statement checker behind its contract.

use super::concepts::calls::interface::CallsServicePort;
use super::concepts::checks::interface::ChecksServicePort;
use super::concepts::select::interface::SelectServicePort;
use crate::typing_sessions::interface::StatementTypingServicePort;

/// Bind the checks for the statement kinds and final output.
pub(crate) fn new(
    selects: impl SelectServicePort,
    calls: impl CallsServicePort,
    checks: impl ChecksServicePort,
) -> impl StatementTypingServicePort {
    super::service::StatementTypingService::new(selects, calls, checks)
}
