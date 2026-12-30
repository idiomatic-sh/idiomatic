//! Bind the compiled program, direct-match executor, and recorder.

use super::interface::ExecuteServicePort;
use super::service::ExecuteService;
use instrumentation::Instruments;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::DirectProgram;

/// Construct the canonical execution service.
pub(crate) fn new(
    program: DirectProgram,
    direct_match: impl DirectMatchServicePort,
    instruments: impl Instruments,
) -> impl ExecuteServicePort {
    ExecuteService::new(program, direct_match, instruments)
}
