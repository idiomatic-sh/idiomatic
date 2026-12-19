//! Bind TypeScript's project services to the supplied instruments.
use super::use_case::ProjectUseCaseImpl;
use crate::domain::catalogs::interface::CatalogsServicePort;
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::ProjectPorts;
use ryo_language::Instruments;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;

/// Construct the project use case with the caller's manifest readers and services.
pub(crate) fn new<I, Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>(
    instruments: I,
    ports: ProjectPorts<Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>,
) -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    Npm: ManifestReadingOutboundPort + 'static,
    Pnpm: ManifestReadingOutboundPort + 'static,
    Bun: ManifestReadingOutboundPort + 'static,
    Config: ManifestReadingOutboundPort + 'static,
    N: NotesOutboundPort,
    M: ManifestsServicePort<Instruments = I>,
    P: PackagesServicePort<Instruments = I>,
    C: CatalogsServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    X: ProjectContextServicePort + Send + Sync,
    F: FilesServicePort + Send + Sync,
{
    ProjectUseCaseImpl::new(instruments, ports)
}
