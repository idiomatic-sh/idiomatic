//! Independent bindings for project input ports.
use crate::author::concepts::decoded::interface::DecodedServicePort;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::concepts::shapes::interface::ShapesServicePort;

/// Bind one dependency to the caller's recorder for a project or a file walk.
/// Each selection consumes its own binding and constructs just the requested service.
pub trait ProjectInputsServicePort {
    /// Binding for the edge-selected worker constructors.
    type Registration;
    /// Select provider registration instead of a single project policy.
    fn registration(self) -> Self::Registration;

    /// Classify a path against a provider’s manifest names.
    fn files(self) -> impl FilesServicePort + Send + Sync + 'static;

    /// Interpret the host’s observations for a project.
    fn context(self) -> impl ProjectContextServicePort + Send + Sync + 'static;

    /// Select a measured shape index for this worker.
    fn shapes(self) -> impl ShapesServicePort + Send + Sync + 'static;
    /// Select a decoder using this worker's recorder.
    fn decoded(self) -> impl DecodedServicePort + Clone + Send + Sync + 'static;
}
