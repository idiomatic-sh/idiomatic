//! Bind the caller's validation workflow and SDK instrumentation.

use super::entry::ValidateEntryService;
use super::interface::ValidateEntryServicePort;
use instrumentation::Instruments;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// Construct the SDK entry once for a reusable validator.
pub(crate) fn new(
    workflow: impl ValidateUseCase,
    instruments: impl Instruments,
) -> impl ValidateEntryServicePort {
    ValidateEntryService::new(workflow, instruments)
}
