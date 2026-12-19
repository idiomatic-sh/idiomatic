//! Bind the project's manifest rules.
use super::interface::ManifestsServicePort;
use super::service::ManifestsService;
use crate::domain::packages::interface::CombineDeclarationsServicePort;
use ryo_language::Instruments;

/// Select project phases and reconcile declarations from multiple manifest readers.
pub(crate) fn new<I>(
    instruments: I,
) -> impl ManifestsServicePort<Instruments = I> + CombineDeclarationsServicePort
where
    I: Instruments,
{
    ManifestsService::new(instruments)
}
