//! The types of the `scaffold` use case: plain data, public fields and derives, with no constructor and no inherent impl.

use std::collections::BTreeMap;

use tastemaker_values::domain::entries::types::Setting;
use tastemaker_values::domain::files::types::MachinePath;
use tastemaker_values::domain::packages::types::DefinitionName;
use tastemaker_values::domain::paths::types::RepoPath;
use tastemaker_values::domain::writing::types::Writing;

/// What `scaffold` is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaffoldRequest {
    /// Where to look for the workspace.
    pub start: MachinePath,
    /// The entry, by its alias or its definition's name, or as `explain` names it.
    pub entry: DefinitionName,
    /// The directory a spec entry's instance is written at, relative to the start.
    pub at: RepoPath,
    /// The captures and params given, by name.
    pub set: BTreeMap<Setting, Setting>,
    /// Whether it writes.
    pub writing: Writing,
}

/// What `scaffold` answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaffoldReport {
    /// The files written, or that would be.
    pub written: Vec<RepoPath>,
    /// The files that already exist, which it never overwrites.
    pub kept: Vec<RepoPath>,
}

/// The workspace found, and everything it names read.
#[derive(Debug)]
pub struct Workspace {
    /// Where the workspace was found.
    pub found: std::sync::Arc<dyn crate::outbound::repository::interface::FoundRepository>,
    /// The workspace and everything it names, read.
    pub loaded: tastemaker_values::domain::definitions::types::LoadedWorkspace,
}

/// Number of staged files in one fixed-point iteration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StagedFileCount(pub usize);

/// Total byte length of staged file contents in one fixed-point iteration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StagedByteCount(pub usize);

/// 64-bit hash component of a staged tree snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StagedHash(pub u64);

/// Compact fixed-size digest of staged file contents for cycle detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StagedDigest {
    /// Number of staged files.
    pub files: StagedFileCount,
    /// Sum of file lengths in bytes.
    pub bytes: StagedByteCount,
    /// Hash over entries in ascending path order.
    pub forward: StagedHash,
    /// Hash over entries in descending path order with lengths.
    pub reverse: StagedHash,
}

/// The prospective files and any remaining ownership conflict in one rendering pass.
#[derive(Debug)]
pub(super) struct RenderedDrafts {
    /// Each unambiguous, active output.
    pub texts: BTreeMap<RepoPath, tastemaker_values::domain::files::types::FileText>,
    /// An overlap can disappear as conditions settle.
    pub conflict: Option<super::errors::ScaffoldError>,
}
