//! Select the worker projection writer and its recording scope.
use super::interface::ProjectOutputServicePort;
use super::service::ProjectOutputService;
use instrumentation::Instruments;

/// Retain one recorder across distinct projection writes.
pub fn new<I>(instruments: I) -> impl ProjectOutputServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    ProjectOutputService::new(instruments)
}
