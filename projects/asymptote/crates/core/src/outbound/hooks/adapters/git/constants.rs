//! What the git adapter asks git with, and the child it writes an executable script with.

use asymptote_values::domain::git::constants::REV_PARSE_COMMAND;

/// The question that answers where git keeps a path of its own directory, honoring `core.hooksPath` and worktrees.
pub(super) const GIT_PATH: [&str; 2] = [REV_PARSE_COMMAND, "--git-path"];
/// The directory of hooks, in git's own directory.
pub(super) const HOOKS: &str = "hooks";
/// Why a hook name that is not a safe single segment is refused.
pub(super) const INVALID_HOOK_NAME: &str = "it is not a valid single-segment git hook name";
/// Why installing over a symlink is refused.
pub(super) const SYMLINK_REFUSED: &str = "refusing to overwrite a symlink";
/// Why installing over a directory is refused.
pub(super) const DIRECTORY_REFUSED: &str = "refusing to overwrite a directory";
/// The shell a child writes a hook script with.
#[cfg(unix)]
pub(super) const SHELL: &str = "/bin/sh";
/// What that child runs: it creates a unique sibling temp file in `$1`, writes standard input to it, sets mode `0755`,
/// checks that `$2` is neither a symlink nor a directory, and atomically renames the temp file into `$2`. A child writes
/// it so no writable descriptor this multi-threaded process holds can leak across a fork on another thread (preventing
/// `ETXTBSY`), and atomic rename prevents partial writes, mode-change races, and symlink target overwrites.
#[cfg(unix)]
pub(super) const WRITE_EXECUTABLE: [&str; 3] = [
    "-c",
    "set -eu; tmp=$(mktemp \"$1/.asymptote-hook.XXXXXX\"); trap 'rm -f -- \"$tmp\"' EXIT; cat > \"$tmp\"; chmod 755 -- \"$tmp\"; if [ -L \"$2\" ] || [ -d \"$2\" ]; then exit 1; fi; mv -f -- \"$tmp\" \"$2\"; trap - EXIT",
    "sh",
];
