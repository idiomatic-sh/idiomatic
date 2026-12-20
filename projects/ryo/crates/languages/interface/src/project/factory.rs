//! Compose one language's project and worker construction policies.
use super::interface::ProjectServicePort;
use super::service::ProjectService;
use instrumentation::Instruments;

/// Bind independently selected project and worker inputs to the registration kit.
pub(crate) fn new<I, P, W>(
    instruments: I,
    project: P,
    worker: W,
) -> impl ProjectServicePort<I, P, W, Project = P, Worker = W>
where
    I: Instruments,
{
    ProjectService::new(instruments, project, worker)
}
