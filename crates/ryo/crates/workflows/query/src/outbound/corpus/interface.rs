//! What the `corpus` outbound port promises to the query workflow.

use super::errors::CorpusError;
use super::types::{
    CorpusEntry, CorpusInventory, CorpusListing, ExecutablePermission, FileStat, FileVersion,
    OriginatingRoot, ReadFailure, RootState,
};
use ryo_language::{FilePath, ObservedEntryState};
use std::path::Path;

/// Owns repository file discovery, content reads, metadata stats, and project entry observations.
pub trait CorpusPort: Send + Sync {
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

    /// Reopens a missing contribution at closed collection to capture the host error or fallback
    /// refusal text.
    fn missing_contribution(&self, root: &OriginatingRoot, path: &FilePath) -> ReadFailure;

    /// Returns live metadata for a regular file, missing path, or non-file entry.
    ///
    /// # Errors
    ///
    /// Returns [`CorpusError::Unreadable`] when metadata inspection fails for a reason other than
    /// `NotFound`.
    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError>;

    /// Reads the effective executable permission for `path`, preserving native errors including
    /// `NotFound`.
    ///
    /// # Errors
    ///
    /// Returns [`ReadFailure`] when the file or its metadata cannot be read.
    fn executable(&self, path: &FilePath) -> Result<ExecutablePermission, ReadFailure>;

    /// Observes whether `path` is a file, directory, other entry, missing, or unknown for project
    /// lookups, memoized per corpus value.
    fn observe_entry(&self, path: &Path) -> ObservedEntryState;

    /// Visits recorded entry observations in sorted native-path order, lending each path.
    fn observed(&self, visit: impl FnMut(&Path, ObservedEntryState));
}
