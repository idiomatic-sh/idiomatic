//! Bind the project's manifest rules.

use super::interface::ManifestsServicePort;
use crate::domain::packages::interface::CombineDeclarationsServicePort;

/// Select project phases and reconcile declarations from multiple manifest readers.
pub(crate) fn new<I>(
    instruments: I,
) -> impl ManifestsServicePort<Instruments = I> + CombineDeclarationsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::ManifestsService::new(instruments)
}
