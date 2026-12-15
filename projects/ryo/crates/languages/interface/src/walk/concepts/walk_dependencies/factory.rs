//! Compose one language's project and worker construction policies.
use super::interface::WalkDependenciesServicePort;
use super::service::WalkDependenciesService;
use instrumentation::Instruments;

/// Bind independently selected project and worker inputs to the registration kit.
pub(crate) fn new<I, P, W>(
    instruments: I,
    project: P,
    worker: W,
) -> impl WalkDependenciesServicePort<I, Project = P, Worker = W>
where
    I: Instruments,
{
    WalkDependenciesService::new(instruments, project, worker)
}
