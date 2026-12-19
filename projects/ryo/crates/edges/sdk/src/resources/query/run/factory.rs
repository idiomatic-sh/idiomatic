//! Bind the supplied query workflow for SDK tabular rows dispatch.

use super::entry::RunEntryService;
use super::interface::RunEntryServicePort;
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Bind a reusable rows entry.
pub(crate) fn new(
    workflow: impl QueryUseCase,
    instruments: impl Instruments,
) -> impl RunEntryServicePort {
    RunEntryService::new(workflow, instruments)
}
