//! Registration inputs selected by the caller.
use super::interface::ProjectServicePort;
use super::types::{WalkSelection, WorkerSelection};
use crate::author::types::ProjectDependencies;

use instrumentation::{Instruments, PointName};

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

impl<I: Instruments, P, W> ProjectServicePort<I, P, W> for ProjectService<I, P, W> {
    type Project = P;
    type Worker = W;
    fn into_worker(self) -> WorkerSelection<I, W> {
        WorkerSelection {
            instruments: self.instruments,
            worker: self.worker,
        }
    }
    fn project<F, C>(&self) -> ProjectDependencies<F, C>
    where
        P: Fn() -> ProjectDependencies<F, C>,
    {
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
