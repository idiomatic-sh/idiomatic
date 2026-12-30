//! Bind the caller-selected program, direct-match executor, and recorder into the engine.

use crate::execute::interface::ExecuteServicePort;
use instrumentation::Instruments;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::DirectProgram;

/// Construct the canonical execution engine from caller-selected ports.
#[must_use = "use the execution engine to evaluate files against the bound program"]
pub fn new(
    program: DirectProgram,
    direct_match: impl DirectMatchServicePort,
    instruments: impl Instruments,
) -> impl ExecuteServicePort {
    crate::execute::factory::new(program, direct_match, instruments)
}
