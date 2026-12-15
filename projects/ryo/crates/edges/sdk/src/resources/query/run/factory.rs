//! Bind the supplied rows workflow for SDK dispatch.
use super::entry::RunEntryService;
use super::interface::RunEntryServicePort;
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;

/// Bind a reusable rows entry.
pub(crate) fn new(
    workflow: impl RowsUseCase,
    instruments: impl Instruments,
) -> impl RunEntryServicePort {
    RunEntryService::new(workflow, instruments)
}
