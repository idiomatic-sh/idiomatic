//! Select absence probes for the tree and filled relations.
use super::interface::SetsBindingServicePort;
use super::service::SetsFactory;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Select read-only probes with the worker's recorder.
pub fn new<I>(
    instruments: I,
) -> impl SetsBindingServicePort + ObservationServicePort<Kit = I> + Clone
where
    I: Instruments,
{
    SetsFactory::new(instruments)
}
