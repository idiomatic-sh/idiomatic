//! Bind the clauses pass to its caller-selected dependencies.
use super::interface::ClausesServicePort;
use super::service::ClausesService;
use instrumentation::Instruments;

/// Construct the configured clauses pass.
pub(crate) fn new(instruments: impl Instruments) -> impl ClausesServicePort {
    ClausesService::new(instruments)
}
