//! Construction policies selected by the application.

use super::types::WorkerSelection;
use crate::author::types::ProjectDependencies;

use instrumentation::Instruments;

/// Select a provider's project input and retain only worker policy after registration.
pub trait ProjectServicePort<I: Instruments, P, W>: Sized {
    /// Project selection at the application edge.
    type Project;
    /// Worker selection at the application edge.
    type Worker;
    /// Release the selected worker constructor and kit after project selection.
    fn into_worker(self) -> WorkerSelection<I, W>;
    /// Build the project inputs once before binding the worker.
    fn project<F, C>(&self) -> ProjectDependencies<F, C>
    where
        P: Fn() -> ProjectDependencies<F, C>;
}
