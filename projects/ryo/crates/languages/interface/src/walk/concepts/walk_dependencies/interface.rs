//! Construction policies selected by the application.

use crate::author::types::ProjectDependencies;
use crate::walk::concepts::bound_walk::interface::BoundWalkServicePort;
use instrumentation::Instruments;

/// Select a provider's project input and retain only worker policy after registration.
pub trait WalkDependenciesServicePort<I: Instruments>: Sized {
    /// Project selection at the application edge.
    type Project;
    /// Worker selection at the application edge.
    type Worker;
    /// Bind the provider's private constructors without exposing their implementations.
    type Bound<C, R>: From<(Self, C)>
        + BoundWalkServicePort<Roles = R, Constructors = C>
        + Send
        + Sync
        + 'static
    where
        C: Copy + Send + Sync + 'static,
        Self::Worker: Fn(I) -> R + Send + Sync + 'static;
    /// Build the project inputs once before binding the worker.
    fn project<F, C>(&self) -> ProjectDependencies<F, C>
    where
        Self::Project: Fn() -> ProjectDependencies<F, C>;
}
