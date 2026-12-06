//! The words of git's command line the git adapters share.

/// The program.
pub const GIT: &str = "git";
/// The subcommand that answers questions about revisions and paths.
pub const REV_PARSE_COMMAND: &str = "rev-parse";
/// The question that answers where the working tree of the repository starts.
pub const TOP_LEVEL: [&str; 2] = [REV_PARSE_COMMAND, "--show-toplevel"];
/// What git says outside a repository.
pub const NOT_A_REPOSITORY: &str = "not a git repository";
/// Git's repository-scoped variables (`git rev-parse --local-env-vars`). A hook carrying any of them
/// into a different repository can redirect the index, objects, refs or configuration to the original.
pub const HOOK_VARIABLES: [&str; 15] = [
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_WORK_TREE",
    "GIT_PREFIX",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_GRAFT_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
];
