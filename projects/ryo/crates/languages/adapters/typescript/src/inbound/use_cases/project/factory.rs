//! Bind TypeScript's project services to the supplied instruments.

use super::use_case::ProjectUseCaseImpl;
use crate::domain::catalogs::interface::ResolveCatalogs;
use crate::domain::links::interface::ResolveLinks;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::ProjectPorts;

/// Construct the project use case with the caller's manifest readers and services.
pub(crate) fn new<I, Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>(
    instruments: I,
    ports: ProjectPorts<Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: ryo_language::Instruments,
    Npm: ManifestReadingOutboundPort + 'static,
    Pnpm: ManifestReadingOutboundPort + 'static,
    Bun: ManifestReadingOutboundPort + 'static,
    Config: ManifestReadingOutboundPort + 'static,
    N: NotesOutboundPort,
    M: ManifestsServicePort<Instruments = I>,
    P: PackagesServicePort<Instruments = I>,
    C: ResolveCatalogs + Send + Sync,
    L: ResolveLinks + Send + Sync,
    X: ryo_language::ProjectContextServicePort + Send + Sync,
    F: ryo_language::FilesServicePort + Send + Sync,
{
    ProjectUseCaseImpl::new(instruments, ports)
}
