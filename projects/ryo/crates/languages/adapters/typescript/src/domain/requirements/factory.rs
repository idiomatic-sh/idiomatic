//! Select the project policies for requirements.
use super::interface::RequirementsServicePort;
use super::service::RequirementsService;
use crate::domain::packages::interface::RelativePathsServicePort;
use ryo_language::Instruments;

/// Construct this service with the caller's recorder and policies.
pub(crate) fn new<I, P>(instruments: I, packages: P) -> impl RequirementsServicePort + Clone
where
    I: Instruments,
    P: RelativePathsServicePort,
    P: Clone,
{
    RequirementsService::new(instruments, packages)
}
