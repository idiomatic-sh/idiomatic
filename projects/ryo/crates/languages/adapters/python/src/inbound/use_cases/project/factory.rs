//! Bind one worker for grouped and per-file project requests.
use super::use_case::ProjectUseCaseImpl;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::merging::interface::MergingServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::project_namespace::interface::ProjectNamespaceServicePort;
use crate::inbound::use_cases::project::use_case::ManifestBatch;
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::ProjectPorts;
use ryo_language::Instruments;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
/// The caller supplies a complete set of project policies.
pub(crate) fn new<R, C, N, I, F, P, M, L, S, G, A, D, H>(
    instruments: I,
    symbols: H,
    readers: R,
    ports: ProjectPorts<C, N, F, P, M, L, S, G, A, D>,
) -> impl ProviderServicePort<Derived = Linked> + PerFileProject
where
    F: FilesServicePort + Send + Sync,
    P: ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: Fn(&[ManifestFile], &mut ManifestBatch<'_>) + Send + Sync,
    C: ModuleContextOutboundPort,
    N: NotesOutboundPort,
    I: Instruments,
    H: ManifestServicePort<Kit = I>,
{
    ProjectUseCaseImpl::new(instruments, symbols, readers, ports)
}
