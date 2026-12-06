//! The types of the `repository` port: plain data, public fields and derives, with no constructor and no inherent
//! impl.

use asymptote_values::domain::operations::types::{OperationText, Revision};
use asymptote_values::domain::renames::types::{Introduction, Rename, RenameEvent};
use asymptote_values::domain::violations::types::RepoPath;

/// The Git endpoints whose changed names select a tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangedPaths {
    /// The caller's literal file paths, made absolute at the CLI edge.
    Files(Vec<std::path::PathBuf>),
    /// All net on-disk changes relative to HEAD.
    WorkingTree,
    /// The index compared with HEAD, or the empty tree on an unborn branch.
    Staged,
    /// A committed branch diff from its merge base to its tip.
    Commits {
        /// Their common ancestor. Both selection and the accepted baseline use this commit.
        merge_base: Revision,
        /// The checked branch's HEAD.
        head: Revision,
        /// The resolved revision whose accepted findings check compares against.
        against: Revision,
    },
}

/// Distinct manifest-relative Git globs selected by a check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Targets(
    pub std::collections::BTreeSet<asymptote_values::domain::manifest::types::Pathspec>,
);

/// A file as a revision holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedFile {
    /// Its path, relative to the product.
    pub path: RepoPath,
    /// Its text.
    pub text: OperationText,
}

/// The renames git reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Renames(pub Vec<Rename>);

/// First-parent commits with their renames, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameHistory(pub Vec<RenameEvent>);

/// The commits that added files of the lock, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Introductions(pub Vec<Introduction>);

/// The files of a revision beneath a path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackedFiles(pub Vec<TrackedFile>);

/// Every file of a repository's working tree, tracked and untracked but not ignored, listed once for every product
/// in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    /// The repository's top, the directory its paths are written from.
    pub top: std::path::PathBuf,
    /// The files, each a path from the top, sorted.
    pub files: Vec<RepoPath>,
}

/// Files of the working tree, sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files(pub Vec<RepoPath>);

/// What one git command printed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Printed(pub Box<str>);

/// Which Git operation interprets the pathspec and exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitQuery {
    /// A repository command succeeds on zero and reads temporary-index paths literally.
    Command,
    /// Match a Git glob; zero is unchanged, one is changed.
    TargetDiff,
    /// List literal filenames matching a Git glob from the prepared index.
    TargetPaths,
    /// Ask Git for its absolute index path in the caller's working directory.
    HookIndex,
}

/// A git command line, after `git`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitArguments<'a>(pub Vec<&'a str>);

/// Owns a temporary checkout until the last selected tool exits.
#[derive(Debug)]
pub struct StagedSnapshot {
    /// Temporary checkout; dropping the connection removes its files and writable Git metadata.
    pub(crate) checkout: tempfile::TempDir,
    /// Real repository root used only to map product names for display.
    pub(crate) source: std::path::PathBuf,
    /// The requested starting directory in the staged checkout.
    pub(crate) start: asymptote_values::domain::manifest::types::ProductRoot,
}
