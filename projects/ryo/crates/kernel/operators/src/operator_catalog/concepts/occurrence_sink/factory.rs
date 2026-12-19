//! Visit matching source ranges using the current file dictionary and row sink.
use super::interface::OccurrenceSinkServicePort;
use super::service::OccurrenceSinkService;
use instrumentation::Instruments;

/// Bind the worker selection for all subsequent loans.
pub fn new<I>(instruments: I) -> impl OccurrenceSinkServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    OccurrenceSinkService::new(instruments)
}
