//! Compose one language's project and worker construction policies.
use crate::project::interface::ProjectServicePort;

use instrumentation::Instruments;

/// Bind independently selected project and worker inputs to the registration kit.
pub fn new<I, P, W>(
    instruments: I,
    project: P,
    worker: W,
) -> impl ProjectServicePort<I, P, W, Project = P, Worker = W>
where
    I: Instruments,
{
    crate::project::factory::new(instruments, project, worker)
}
