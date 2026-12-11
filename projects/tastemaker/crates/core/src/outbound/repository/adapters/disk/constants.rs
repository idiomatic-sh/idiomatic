//! The names the disk adapter looks for and skips.

/// A workspace's file.
pub(super) const WORKSPACE_FILE: &str =
    tastemaker_values::domain::definitions::constants::WORKSPACE_FILE;
/// What marks a repository's root: a directory, or a file in a linked worktree.
pub(super) const GIT: &str = tastemaker_values::domain::definitions::constants::GIT;
/// Who declares the directories every walk skips, as `explain` says it.
pub(super) const TASTEMAKER: &str = tastemaker_values::domain::findings::constants::TASTEMAKER;
/// Why a path in the tree is refused when its name is not UTF-8: every path a rule reads and a finding names is text.
pub(super) const NOT_UTF8: &str = tastemaker_values::domain::paths::constants::NOT_UTF8;

/// The prefix of a verbatim Windows path, which `canonicalize` gives there.
pub(super) const VERBATIM: &str = r"\\?\";
/// Why a symbolic link is refused on read, write, walk, or ancestor traversal.
pub(super) const SYMLINK_REFUSED: &str = "symbolic links are not followed";
/// Why a path that escapes the repository root is refused.
pub(super) const ESCAPES_ROOT: &str = "path escapes the repository root";
/// Why a walk fails when a worker thread panicked and poisoned a shared mutex.
pub(super) const WALK_POISONED: &str = "walk worker panicked";
/// Upper bound on parallel walker threads.
pub(super) const WALK_THREADS: usize = 8;
/// Separator between segments of a repository path.
pub(super) const SEPARATOR: char = '/';
/// Windows path separator, rejected in repository paths.
pub(super) const BACKSLASH: char = '\\';
/// NUL byte, rejected in repository paths.
pub(super) const NUL: char = '\0';
/// Parent-directory segment, rejected in repository paths.
pub(super) const PARENT: &str = tastemaker_values::domain::paths::constants::PARENT;
