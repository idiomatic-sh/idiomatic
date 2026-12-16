//! Select absence probes for the tree and filled relations.
use super::service::SetsService;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use instrumentation::Instruments;

/// Select read-only probes with the worker's recorder.
pub fn new<I>(instruments: I) -> impl SetsBindingServicePort<Policy = I> + Clone
where
    I: Instruments,
{
    SetsService::new(instruments)
}
