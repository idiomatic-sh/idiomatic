//! What the `corpus` outbound port promises to the query workflow.

use super::errors::CorpusError;
use super::types::{
    ConsultedAncestor, CorpusEntry, CorpusInventory, CorpusListing, FileStat, FileVersion,
    RequestRoot, RootState,
};
use ryo_language::author::types::{FilePath, ObservedEntryState};
use std::path::Path;

/// Owns repository file discovery, content reads, metadata stats, and project entry observations.
pub(crate) trait CorpusOutboundPort: Send + Sync {
    /// Lists the files of one request: walks the root for `Walked`, or retains caller paths for
    /// `Listed` with no filesystem calls.
    ///
    /// # Errors
    ///
    /// Returns [`CorpusError`] when a walked root is unreadable or not a directory.
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError>;

    /// Reads one file version, returning shared bytes and its observed stamp.
    ///
    /// # Errors
    ///
    /// Returns [`CorpusError::Missing`] if absent, [`CorpusError::Unreadable`] on other I/O
    /// failures, or [`CorpusError::Unstable`] if the observed length or stamp disagrees with the
    /// single `fstat`.
    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError>;

    /// Reports whether a project may be read beneath this corpus's root.
    fn root(&self) -> RootState;

    /// Returns live metadata for a regular file, missing path, or non-file entry.
    ///
    /// # Errors
    ///
    /// Returns [`CorpusError::Unreadable`] when metadata inspection fails for a reason other than
    /// `NotFound`.
    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError>;

    /// Observes whether `path` is a file, directory, other entry, missing, or unknown for project
    /// lookups.
    fn observe_entry(&self, path: &Path) -> ObservedEntryState;

    /// Validates one pure parent-ancestor consulted dependency (e.g. `../.cargo/config.toml`)
    /// outside the repository root for cache publication and invalidation without widening
    /// `inventory`, `read`, `stat`, or `observe_entry` containment.
    fn consulted_ancestor(&self, path: &FilePath) -> ConsultedAncestor;

    /// Returns a handle to this corpus re-rooted at `root` for dynamic per-request disk roots.
    fn for_root(&self, root: RequestRoot) -> Self
    where
        Self: Sized;
}
