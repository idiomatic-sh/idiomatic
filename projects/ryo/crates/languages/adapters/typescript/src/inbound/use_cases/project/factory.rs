//! Bind TypeScript's project services to the supplied instruments.
use super::use_case::ProjectUseCaseImpl;
use crate::domain::catalogs::interface::ResolveCatalogs;
use crate::domain::links::interface::ResolveLinks;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::ProjectPorts;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{FilesServicePort, Instruments, NoPerFileProject, ProjectContextServicePort};

/// Construct the project use case with the caller's manifest readers and services.
pub(crate) fn new<I, Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>(
    instruments: I,
    ports: ProjectPorts<Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    Npm: ManifestReadingOutboundPort + 'static,
    Pnpm: ManifestReadingOutboundPort + 'static,
    Bun: ManifestReadingOutboundPort + 'static,
    Config: ManifestReadingOutboundPort + 'static,
    N: NotesOutboundPort,
    M: ManifestsServicePort<Instruments = I>,
    P: PackagesServicePort<Instruments = I>,
    C: ResolveCatalogs + Send + Sync,
    L: ResolveLinks + Send + Sync,
    X: ProjectContextServicePort + Send + Sync,
    F: FilesServicePort + Send + Sync,
{
    ProjectUseCaseImpl::new(instruments, ports)
}
