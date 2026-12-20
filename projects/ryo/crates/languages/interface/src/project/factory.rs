//! Compose one language's project and worker construction policies.
use super::interface::{ProjectServicePort, WorkerRoles};
use super::service::ProjectService;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::types::ProjectDependencies;
use instrumentation::Instruments;

/// Bind independently selected project and worker inputs to the registration kit.
pub(crate) fn new<I, F, C, P, R, W>(
    instruments: I,
    project: P,
    worker: W,
) -> impl ProjectServicePort<I, Files = F, Context = C, Project = P, Worker = W>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    P: Fn() -> ProjectDependencies<F, C>,
    R: WorkerRoles,
    W: Fn(I) -> R,
{
    ProjectService::new(instruments, project, worker)
}
