//! Bind the selected fact source before creating any workers.
use super::interface::ParsedFileVisitServicePort;
use super::service::ParsedFileVisitService;
use crate::connection::concepts::facts::interface::FactsServicePort;
use instrumentation::Instruments;
/// Hold onto the provider's encoding and measurement policies for all files.
pub fn new<I>(facts: impl FactsServicePort<I>, instruments: I) -> impl ParsedFileVisitServicePort<I>
where
    I: Instruments,
{
    ParsedFileVisitService::new(facts, instruments)
}
