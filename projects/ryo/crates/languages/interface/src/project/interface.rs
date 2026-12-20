//! Construction policies selected by the application.

use super::types::WorkerSelection;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::types::ProjectDependencies;

use instrumentation::Instruments;

/// Nominal worker role bundle produced per language reader.
pub trait WorkerRoles {}

/// Select a provider's project input and retain only worker policy after registration.
pub trait ProjectServicePort<I: Instruments>: Sized {
    /// Manifest classifier selected at the application edge.
    type Files: FilesServicePort + Send + Sync + 'static;
    /// Project context policy selected at the application edge.
    type Context: ProjectContextServicePort + Send + Sync + 'static;
    /// Project selection at the application edge.
    type Project: Fn() -> ProjectDependencies<Self::Files, Self::Context>;
    /// Worker selection at the application edge.
    type Worker;
    /// Release the selected worker constructor and kit after project selection.
    fn into_worker(self) -> WorkerSelection<I, Self::Worker>;
    /// Build the project inputs once before binding the worker.
    fn project(&self) -> ProjectDependencies<Self::Files, Self::Context>;
}
