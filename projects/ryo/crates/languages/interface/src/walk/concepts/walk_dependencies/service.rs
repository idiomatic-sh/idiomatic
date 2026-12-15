//! Registration inputs selected by the caller.
use super::interface::WalkDependenciesServicePort;
use crate::author::types::ProjectDependencies;
use crate::walk::concepts::bound_walk::interface::BoundWalkServicePort;
use crate::walk::concepts::bound_walk::types::WalkParts;
use instrumentation::Instruments;

/// Keep the project selector only until the provider binds its worker components.
pub(super) struct WalkDependenciesService<I, P, W> {
    /// Kit shared by all workers of this registration.
    instruments: I,
    /// Project policy selected by the caller.
    project_policy: P,
    /// Worker inputs selected by the caller.
    worker: W,
}

impl<I: Instruments, P, W> WalkDependenciesService<I, P, W> {
    /// Bind both independent policies at registration.
    pub(super) const fn new(instruments: I, project: P, worker: W) -> Self {
        Self {
            instruments,
            project_policy: project,
            worker,
        }
    }
}

impl<I: Instruments, P, W> WalkDependenciesServicePort<I> for WalkDependenciesService<I, P, W> {
    type Project = P;
    type Worker = W;
    type Bound<C, R>
        = BoundWalkService<I, W, C>
    where
        C: Copy + Send + Sync + 'static,
        W: Fn(I) -> R + Send + Sync + 'static;
    fn project<F, C>(&self) -> ProjectDependencies<F, C>
    where
        P: Fn() -> ProjectDependencies<F, C>,
    {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkDependenciesService.project)
            )),
            &self.project_policy,
        )
    }
}

/// Worker policy and selected constructors, after the project has been prepared.
pub(super) struct BoundWalkService<I, W, C> {
    /// Registration's shared recorder.
    instruments: I,
    /// Caller-selected roles.
    worker: W,
    /// Selected provider constructors.
    constructors: C,
}

impl<I: Instruments, W, C> BoundWalkService<I, W, C> {
    /// Bind the selected private constructors after project creation.
    pub(super) const fn new(instruments: I, worker: W, constructors: C) -> Self {
        Self {
            instruments,
            worker,
            constructors,
        }
    }
}
impl<I: Instruments, P, W, C> From<(WalkDependenciesService<I, P, W>, C)>
    for BoundWalkService<I, W, C>
{
    fn from((selection, constructors): (WalkDependenciesService<I, P, W>, C)) -> Self {
        Self::new(selection.instruments, selection.worker, constructors)
    }
}

impl<I: Instruments, C: Copy, W: Fn(I) -> R, R> BoundWalkServicePort for BoundWalkService<I, W, C> {
    type Roles = R;
    type Constructors = C;
    fn parts(&self) -> WalkParts<R, C> {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BoundWalkService.parts)
            )),
            || WalkParts {
                roles: (self.worker)(self.instruments.clone()),
                constructors: self.constructors,
            },
        )
    }
}
