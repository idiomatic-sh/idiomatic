//! Select the project policies for catalogs.
use super::interface::CatalogsServicePort;
use super::service::CatalogsService;
use crate::domain::packages::interface::PackageLocationsServicePort;
use crate::domain::requirements::interface::RequirementsServicePort;
use ryo_language::Instruments;

/// Construct this service with the caller's recorder and policies.
pub(crate) fn new<I, P, R>(
    instruments: I,
    packages: P,
    requirements: R,
) -> impl CatalogsServicePort + Clone
where
    I: Instruments,
    P: PackageLocationsServicePort,
    R: RequirementsServicePort,
    P: Clone,
    R: Clone,
{
    CatalogsService::new(instruments, packages, requirements)
}
