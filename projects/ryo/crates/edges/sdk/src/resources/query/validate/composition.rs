//! Bind the caller's validation workflow and recorder.

use super::interface::ValidateEntryServicePort;
use instrumentation::Instruments;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// Use the same entry for registered and caller-selected workflows.
pub(crate) fn build(
    workflow: impl ValidateUseCase,
    instruments: impl Instruments,
) -> impl ValidateEntryServicePort {
    super::factory::new(workflow, instruments)
}
