//! Bind the supplied query workflow for SDK dispatch.

use super::interface::LintEntryServicePort;
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Bind a reusable query entry.
pub(crate) fn build(
    workflow: impl QueryUseCase,
    instruments: impl Instruments,
) -> impl LintEntryServicePort {
    super::factory::new(workflow, instruments)
}
