//! Select the project policies for links.
use super::interface::LinksServicePort;
use super::service::LinksService;
use crate::domain::packages::interface::PackageLocationsServicePort;
use crate::domain::specifiers::interface::SpecifiersServicePort;
use ryo_language::Instruments;

/// Construct this service with the caller's recorder and policies.
pub(crate) fn new<I, L, P>(instruments: I, links: L, packages: P) -> impl LinksServicePort
where
    I: Instruments,
    L: SpecifiersServicePort,
    P: PackageLocationsServicePort,
{
    LinksService::new(instruments, links, packages)
}
