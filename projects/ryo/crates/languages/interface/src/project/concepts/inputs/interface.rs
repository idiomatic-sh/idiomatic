//! Independent bindings for project input ports.

use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;

/// One use of the caller’s recorder to bind a project dependency.
/// The caller can choose either production port independently of the other.
pub trait ProjectInputsServicePort {
    /// Classify a path against a provider’s manifest names.
    fn files(self) -> impl FilesServicePort + Send + Sync + 'static;

    /// Interpret the host’s observations for a project.
    fn context(self) -> impl ProjectContextServicePort + Send + Sync + 'static;
}
