//! Bind the selected fact source before creating any workers.
use super::interface::FileVisitServicePort;
use super::service::FileVisitService;
use crate::connection::concepts::facts::interface::FactsFactoryServicePort;
use instrumentation::Instruments;
/// Hold onto the provider's encoding and measurement policies for all files.
pub fn new<I: Instruments>(
    facts: impl FactsFactoryServicePort<I>,
    instruments: I,
) -> impl FileVisitServicePort<I> {
    FileVisitService::new(facts, instruments)
}
