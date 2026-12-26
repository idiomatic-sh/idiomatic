//! Bind caller-selected execution engine and recorder ports for batch querying.

use crate::inbound::use_cases::query;
use crate::inbound::use_cases::query::interface::QueryUseCase;
use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;

/// Construct the structural batch query workflow.
#[must_use = "use the query workflow to evaluate source batches against the bound program"]
pub fn new(
    engine: impl ExecuteServicePort,
    instruments: impl Instruments,
) -> impl QueryUseCase {
    query::factory::new(engine, instruments)
}
