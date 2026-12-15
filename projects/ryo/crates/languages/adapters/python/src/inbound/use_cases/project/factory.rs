//! Bind the selected collaborators to the Python project use case.

use super::service::{ProjectPorts, ReaderFactory};
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::merging::interface::MergingServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::project_namespace::interface::ProjectNamespaceServicePort;
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::project::interface::{PerFileProject, ProjectUseCase};

/// Support grouped and per-file requests with the same injected ports.
pub(crate) fn new<R, C, N, I, F, P, M, L, S, G, A, D>(
    ports: ProjectPorts<R, C, N, I, F, P, M, L, S, G, A, D>,
) -> impl ProjectUseCase<Derived = Linked> + PerFileProject
where
    F: ryo_language::FilesServicePort + Send + Sync,
    P: ryo_language::ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: ReaderFactory,
    C: ModuleContextOutboundPort,
    N: NotesOutboundPort,
    I: ryo_language::Instruments,
{
    super::use_case::ProjectUseCaseImpl::new(ports)
}
