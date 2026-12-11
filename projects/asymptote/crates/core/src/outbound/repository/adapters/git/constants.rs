//! What the git adapter asks git with.

use asymptote_values::domain::git::constants::REV_PARSE_COMMAND;

/// The separator of the sections `--format=%x1e` writes.
pub(super) const RECORD: char = '\u{1e}';
/// The revision the working tree stands on.
pub(super) const HEAD: &str = asymptote_values::domain::reports::constants::HEAD;
/// What peels a revision to its commit, after it.
pub(super) const PEEL: &str = "^{commit}";
/// The commit a revision names, quietly.
pub(super) const REV_PARSE: [&str; 4] =
    [REV_PARSE_COMMAND, "--verify", "--quiet", "--end-of-options"];
/// The merge base of two commits.
pub(super) const MERGE_BASE: &str = "merge-base";
/// Whether a manifest-relative pathspec changed, treating each side of a rename separately.
pub(super) const DIFF_TARGET: [&str; 5] = [
    "diff",
    "--quiet",
    "--no-relative",
    "--no-ext-diff",
    "--no-renames",
];
/// Which changed files match a manifest-relative pathspec, treating each side of a rename separately.
pub(super) const DIFF_TARGET_NAMES: [&str; 6] = [
    "diff",
    "--name-only",
    "-z",
    "--no-relative",
    "--no-ext-diff",
    "--no-renames",
];
/// Ask Git for staged changes.
pub(super) const CACHED: &str = "--cached";
/// The status git diff --quiet returns for a difference.
pub(super) const NEGATIVE_ANSWER: i32 = 1;
/// The renames to the index and working tree: git's rename detection at 50 % similarity.
pub(super) const DIFF: [&str; 6] = [
    "diff",
    "--relative",
    "--name-status",
    "--find-renames=50%",
    "-z",
    "--end-of-options",
];
/// The renames of every first-parent commit, oldest first.
pub(super) const LOG_RENAMES: [&str; 9] = [
    "log",
    "--relative",
    "--first-parent",
    "--reverse",
    "--format=format:%x1e%H%x00",
    "--name-status",
    "-z",
    "--find-renames=50%",
    "--end-of-options",
];
/// The files each first-parent commit added, oldest first.
pub(super) const LOG_ADDED: [&str; 8] = [
    "log",
    "--relative",
    "--first-parent",
    "--reverse",
    "--format=format:%x1e%H%x00%P%x00",
    "--name-only",
    "--diff-filter=A",
    "-z",
];
/// What separates options from the revision and the paths that follow it.
pub(super) const END: &str = "--end-of-options";
/// What separates the revision from the paths.
pub(super) const PATHS: &str = "--";
/// The files of a tree beneath a path.
pub(super) const LS_TREE: [&str; 4] = ["ls-tree", "-r", "-z", "--name-only"];
/// A file's text at a revision.
pub(super) const SHOW: &str = "show";
/// The files of the working tree, tracked and untracked but not ignored, from the repository's top.
pub(super) const LS_FILES: [&str; 5] = [
    "ls-files",
    "-z",
    "--cached",
    "--others",
    "--exclude-standard",
];
/// What separates a path's segments as the repository writes them.
pub(super) const SEPARATOR: &str = "/";
/// The untracked files that are not ignored.
pub(super) const UNTRACKED: [&str; 4] = ["ls-files", "-z", "--others", "--exclude-standard"];
/// Where the repository's index file is.
pub(super) const INDEX: [&str; 4] = [
    REV_PARSE_COMMAND,
    "--path-format=absolute",
    "--git-path",
    "index",
];
/// Every untracked file added to an index as intent-to-add, so a diff reads it.
pub(super) const INTENT_TO_ADD: [&str; 4] = ["add", "--intent-to-add", "--", "."];
/// The variable that names the index git reads.
pub(super) const INDEX_FILE: &str = "GIT_INDEX_FILE";
/// What joins a range's two ends.
pub(super) const RANGE: &str = "..";
/// What joins a revision and a path below the current directory, `<rev>:./<path>`.
pub(super) const AT_PATH: &str = ":./";

/// Read repository file paths literally for temporary-index rename projection.
pub(super) const LITERAL: &str = "--literal-pathspecs";
/// The adapter chooses its own pathspec mode for each Git command.
pub(super) const PATHSPEC_VARIABLES: [&str; 4] = [
    "GIT_LITERAL_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
];

/// Use a specific worktree's Git metadata while resolving its index in the caller's directory.
pub(super) const GIT_DIRECTORY: &str = "--git-dir";
/// Git's directory or worktree pointer at the root of the working tree.
pub(super) const GIT_METADATA: &str = ".git";

/// Temporary selector index file inside a private directory.
pub(super) const SCRATCH_INDEX: &str = "index";
/// List matching names without reading the working tree.
pub(super) const SELECT_FILES: [&str; 3] = ["ls-files", "--cached", "-z"];
/// Hash the empty tree using the current repository's object format.
pub(super) const EMPTY_TREE: [&str; 4] = ["hash-object", "-t", "tree", "--stdin"];
/// Hash an empty blob without writing an object.
pub(super) const EMPTY_BLOB: [&str; 2] = ["hash-object", "--stdin"];
/// Read explicit filename records from stdin without writing any objects.
pub(super) const LOAD_FILENAMES: [&str; 4] = ["update-index", "--info-only", "-z", "--index-info"];

/// Git filenames eligible when expanding an editor's glob.
pub(super) const ENUMERATE_FILES: [&str; 5] = [
    "ls-files",
    "-z",
    "--cached",
    "--others",
    "--exclude-standard",
];
/// Include paths removed from this index but present at HEAD.
pub(super) const WITH_HEAD: &str = "--with-tree=HEAD";
/// Characters which introduce a Git wildcard.
pub(super) const GLOB_BYTES: &[u8] = b"*?[";

/// Clone immutable objects locally and materialize only the staged tree.
pub(super) const SHARED_CLONE: [&str; 8] = [
    "clone",
    "--quiet",
    "--local",
    "--shared",
    "--no-checkout",
    "--origin",
    "origin",
    "--",
];
/// Populate the private Git index and worktree from one exact tree.
pub(super) const CHECKOUT_TREE: [&str; 3] = ["read-tree", "--reset", "-u"];
/// Prevent the temporary checkout treating the developer's workspace as a push destination.
pub(super) const REMOVE_SOURCE_REMOTE: [&str; 3] = ["remote", "remove", "origin"];
/// Private copy whose cache-tree Git can safely refresh.
pub(super) const COPIED_INDEX: &str = ".git/asymptote-source-index";
/// Native Git serialization of a complete index.
pub(super) const WRITE_TREE: &str = "write-tree";
/// Git's destination for new tree objects.
pub(super) const OBJECT_DIRECTORY: &str = "GIT_OBJECT_DIRECTORY";
/// The private clone's object database with read-only access to the source's objects.
pub(super) const CLONE_OBJECTS: &str = ".git/objects";

/// Removed names are still owned by HEAD even if an ignore rule now protects them on disk.
pub(super) const REMOVED_PATHS: [&str; 7] = [
    "diff",
    "--cached",
    "--diff-filter=D",
    "--no-renames",
    "--name-only",
    "-z",
    "--",
];
/// Mark still-present removed names for comparison, including deliberately Git-ignored files.
pub(super) const RESTORED_PATHS: [&str; 5] = [
    "add",
    "--intent-to-add",
    "--force",
    "--pathspec-from-file=-",
    "--pathspec-file-nul",
];
/// Private Cargo outputs shared by all tools in one staged checkout.
pub(super) const STAGED_ARTIFACTS: &str = ".git/asymptote-artifacts";

/// Restrict history discovery to Git-detected manifest renames, in repository-relative paths.
pub(super) const MANIFEST_RENAMES: [&str; 5] =
    ["diff", "--no-relative", "--name-status", "-M", "-z"];
/// Manifest paths in the entire Git repository, including its top level.
pub(super) const MANIFEST_GLOB: &str = ":(top,glob)**/asymptote.toml";
