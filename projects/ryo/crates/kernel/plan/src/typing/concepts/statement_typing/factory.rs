//! Construct the statement checker behind its contract.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use super::service::StatementTypingService;
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::checks::interface::ChecksServicePort;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing::concepts::statement_typing::interface::StatementTypingServicePort;
use instrumentation::Instruments;

/// Bind the checks for the statement kinds and final output.
pub fn new(
    resolve: impl ResolveServicePort,
    instruments: impl Instruments,
    selects: impl SelectServicePort,
    calls: impl CallsServicePort,
    checks: impl ChecksServicePort,
) -> impl StatementTypingServicePort {
    StatementTypingService::new(resolve, instruments, selects, calls, checks)
}
