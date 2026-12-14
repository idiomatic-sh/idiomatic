//! Contract for classifying a file's primary role from declared manifest basenames.

use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};

/// Interprets repository-relative file paths against declared manifest names.
pub trait FilesServicePort {
    /// Classifies `path` as `Configuration` if its basename matches any item in `names`, else `Source`.
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole;
}
