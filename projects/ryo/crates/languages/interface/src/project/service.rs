//! Registration inputs selected by the caller.
use super::interface::{ProjectServicePort, WorkerRoles};
use super::types::{TextRoles, WalkSelection, WorkerSelection};
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::types::ProjectDependencies;

use instrumentation::{Instruments, PointName};

impl<W, L, C, S, D, R> WorkerRoles for TextRoles<W, L, C, S, D, R> {}

/// Keep the project selector only until the provider binds its worker components.
pub(super) struct ProjectService<I, P, W> {
    /// Kit shared by all workers of this registration.
    instruments: I,
    /// Project policy selected by the caller.
    project_policy: P,
    /// Worker inputs selected by the caller.
    worker: W,
}

impl<I: Instruments, P, W> ProjectService<I, P, W> {
    /// Bind both independent policies at registration.
    pub(super) const fn new(instruments: I, project: P, worker: W) -> Self {
        Self {
            instruments,
            project_policy: project,
            worker,
        }
    }
}

impl<I, F, C, P, R, W> ProjectServicePort<I> for ProjectService<I, P, W>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    P: Fn() -> ProjectDependencies<F, C>,
    R: WorkerRoles,
    W: Fn(I) -> R,
{
    type Files = F;
    type Context = C;
    type Project = P;
    type Worker = W;
    fn into_worker(self) -> WorkerSelection<I, W> {
        WorkerSelection {
            instruments: self.instruments,
            worker: self.worker,
        }
    }
    fn project(&self) -> ProjectDependencies<F, C> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectService.project)
            )),
            &self.project_policy,
        )
    }
}

impl<I: Instruments> From<I> for WalkSelection<I, (), ()> {
    fn from(instruments: I) -> Self {
        Self {
            instruments,
            project: (),
            worker: (),
        }
    }
}
