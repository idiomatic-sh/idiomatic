//! One explicit project lookup boundary, preserving Disk versus Given semantics.
use crate::domain::module_context::types::ModuleContexts;
use crate::domain::project_namespace::types::EntryPresence;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;

/// Establish package context from the request's permitted repository input.
pub(crate) trait ModuleContextOutboundPort: Send + Sync {
    /// Return known module identities and all examined marker dependencies, or an honest lookup failure.
    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<ModuleContexts, ProjectError>;

    /// Observes whether `path` is a directory under a real `Repository::Disk` root, returning
    /// `None` when the root is not a disk repository or cannot be inspected.
    fn directory_presence(
        &self,
        request: &ProjectRequest<'_>,
        path: &FilePath,
    ) -> Option<EntryPresence>;
}
