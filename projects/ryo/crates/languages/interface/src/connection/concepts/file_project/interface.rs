//! Borrowed repository observation bridge handed to file walks and named readers.

use crate::author::types::{FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope};
use std::path::Path;

/// Borrowed per-visit repository observation bridge handed to file walks and named readers.
pub trait FileProjectServicePort: Sync {
    /// Observes a single repository-relative path.
    fn entry(&self, path: &Path) -> ObservedEntryState;

    /// Observes an ordered batch of repository-relative paths.
    fn entries(&self, paths: &[FilePath]) -> ObservedEntries;

    /// Returns the declared search scope for project-level lookups.
    fn search_scope(&self) -> &ProjectSearchScope;
}
