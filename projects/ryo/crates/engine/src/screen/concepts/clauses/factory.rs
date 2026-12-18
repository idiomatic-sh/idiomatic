//! Bind the clauses pass to its caller-selected dependencies.
use super::interface::ClausesServicePort;

use super::service::ClausesService;
use instrumentation::Instruments;

/// Construct the configured clauses pass.
pub fn new<I>(instruments: I) -> impl ClausesServicePort<Recorder = I>
where
    I: Instruments,
{
    ClausesService::new(instruments)
}
