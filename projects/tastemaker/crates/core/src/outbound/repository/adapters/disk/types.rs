//! The disk adapter's own plain types: a directory it binds, and a project it makes.

use std::path::PathBuf;

use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::Walk;
use tastemaker_values::domain::files::types::{DirectoryName, MachinePath, SkippedDirectory};

/// What walking each component of a repository path beneath its root found without following symbolic links.
pub(super) enum PathState {
    /// An ancestor directory along the path is a symbolic link.
    AncestorSymlink,
    /// The leaf entry itself is a symbolic link.
    LeafSymlink,
    /// Every component exists and none is a symbolic link.
    Existing(std::fs::Metadata),
    /// A component is missing; carries the deepest existing ancestor and the system error.
    Missing {
        /// Deepest existing directory on disk along the path.
        deepest: PathBuf,
        /// The system's `NotFound` error.
        error: std::io::Error,
    },
}

/// A directory of the disk, bound to its root: the files beneath it, walked as the adapter that bound it walks.
#[derive(Debug)]
pub(crate) struct RepositoryDiskRepository {
    /// Its root on the disk.
    pub root: MachinePath,
    /// The directories a walk never goes into, at any depth, from the linked languages.
    pub skipped: Vec<SkippedDirectory>,
    /// The store's directory, never walked.
    pub store: DirectoryName,
    /// Where the nearest `tastemaker.toml` is, when the directory was found by it; its root otherwise.
    pub workspace: tastemaker_values::domain::paths::types::RepoPath,
    /// Where the search for it started, when it was found; its root otherwise.
    pub start: tastemaker_values::domain::paths::types::RepoPath,
}

/// A project directory of the disk, bound to its root, removed with everything in it when it is dropped.
#[derive(Debug)]
pub(crate) struct RepositoryDiskProject {
    /// The directory, bound.
    pub repository: RepositoryDiskRepository,
}

impl Drop for RepositoryDiskProject {
    fn drop(&mut self) {
        // A directory already gone leaves nothing to remove.
        drop(std::fs::remove_dir_all(&*self.repository.root.0));
    }
}

/// One walker thread's files and its first error, handed to the shared walk and failure when the thread's visitor is
/// dropped.
pub(super) struct Kept<'a> {
    /// The files and directories this thread has found.
    pub walk: Walk,
    /// The first error this thread met.
    pub failure: Option<RepositoryError>,
    /// The walk shared by every thread, which receives `walk`.
    pub into: &'a std::sync::Mutex<Walk>,
    /// The failure shared by every thread, which receives `failure` if it holds none.
    pub failed: &'a std::sync::Mutex<Option<RepositoryError>>,
}

impl Drop for Kept<'_> {
    fn drop(&mut self) {
        let mut shared = self
            .into
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.files.append(&mut self.walk.files);
        shared.directories.append(&mut self.walk.directories);
        shared.links.append(&mut self.walk.links);
        let mut failed = self
            .failed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if failed.is_none() {
            *failed = self.failure.take();
        }
    }
}
