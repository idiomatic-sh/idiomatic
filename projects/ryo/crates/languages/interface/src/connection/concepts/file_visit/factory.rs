//! Bind the selected fact source before creating any workers.
use super::interface::FileVisitServicePort;
use super::service::FileVisitService;
use crate::connection::concepts::facts::interface::FactsServicePort;
use instrumentation::Instruments;
/// Hold onto the provider's encoding and measurement policies for all files.
pub fn new<I>(facts: impl FactsServicePort<I>, instruments: I) -> impl FileVisitServicePort<I>
where
    I: Instruments,
{
    FileVisitService::new(facts, instruments)
}
