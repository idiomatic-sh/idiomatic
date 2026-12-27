//! Pure Bash specification constants, bounded storage retain caps, and built-in shell variables.

/// Hexadecimal lowercase literal prefix.
pub(super) const HEX_LOWER: &str = "0x";
/// Hexadecimal uppercase literal prefix.
pub(super) const HEX_UPPER: &str = "0X";

/// Sentinel draft/flat node index meaning "absent".
pub(super) const NONE_NODE: u32 = u32::MAX;

/// Retained flat preorder node buffer capacity cap in worker-local `FlatTreeStorage`.
pub(super) const NODES_RETAIN_CAP: usize = 2048_usize;

/// Retained flat lexical token buffer capacity cap in worker-local `FlatTreeStorage`.
pub(super) const TOKENS_RETAIN_CAP: usize = 4096_usize;

/// Retained draft AST node arena capacity cap in worker-local `FlatTreeStorage`.
pub(super) const DRAFT_RETAIN_CAP: usize = 2048_usize;

/// Retained iterative parser frame stack capacity cap in worker-local `FlatTreeStorage`.
pub(super) const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Retained raw comments buffer capacity cap in worker-local `FlatTreeStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained syntax-error diagnostic buffer capacity cap in worker-local `FlatTreeStorage`.
pub(super) const DIAGNOSTICS_RETAIN_CAP: usize = 64_usize;

/// Standard POSIX and GNU Bash shell environment variables (GNU Bash Manual §5.2).
pub(super) const BASH_BUILTIN_VARIABLES: &[&str] = &[
    "_",
    "BASH",
    "BASHOPTS",
    "BASHPID",
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_ARGV0",
    "BASH_CMDS",
    "BASH_COMMAND",
    "BASH_COMPAT",
    "BASH_ENV",
    "BASH_EXECUTION_STRING",
    "BASH_LINENO",
    "BASH_LOADABLES_PATH",
    "BASH_REMATCH",
    "BASH_SOURCE",
    "BASH_SUBSHELL",
    "BASH_VERSINFO",
    "BASH_VERSION",
    "BASH_XTRACEFD",
    "CDPATH",
    "CHILD_MAX",
    "COLUMNS",
    "COMP_CWORD",
    "COMP_KEY",
    "COMP_LINE",
    "COMP_POINT",
    "COMP_TYPE",
    "COMP_WORDBREAKS",
    "COMP_WORDS",
    "COMPREPLY",
    "COPROC",
    "DIRSTACK",
    "EDITOR",
    "EMACS",
    "ENV",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "EUID",
    "EXECIGNORE",
    "FCEDIT",
    "FIGNORE",
    "FUNCNAME",
    "FUNCNEST",
    "GLOBIGNORE",
    "GROUPS",
    "HISTCMD",
    "HISTCONTROL",
    "HISTFILE",
    "HISTFILESIZE",
    "HISTIGNORE",
    "HISTSIZE",
    "HISTTIMEFORMAT",
    "HOME",
    "HOSTFILE",
    "HOSTNAME",
    "HOSTTYPE",
    "IFS",
    "IGNOREEOF",
    "INPUTRC",
    "INSIDE_EMACS",
    "LANG",
    "LC_ALL",
    "LC_COLLATE",
    "LC_CTYPE",
    "LC_MESSAGES",
    "LC_NUMERIC",
    "LC_TIME",
    "LINENO",
    "LINES",
    "MACHTYPE",
    "MAIL",
    "MAILCHECK",
    "MAILPATH",
    "MAPFILE",
    "OLDPWD",
    "OPTARG",
    "OPTERR",
    "OPTIND",
    "OSTYPE",
    "PAGER",
    "PATH",
    "PIPESTATUS",
    "POSIXLY_CORRECT",
    "PPID",
    "PROMPT_COMMAND",
    "PROMPT_DIRTRIM",
    "PS0",
    "PS1",
    "PS2",
    "PS3",
    "PS4",
    "PWD",
    "RANDOM",
    "READLINE_ARGUMENT",
    "READLINE_LINE",
    "READLINE_MARK",
    "READLINE_POINT",
    "REPLY",
    "SECONDS",
    "SHELL",
    "SHELLOPTS",
    "SHLVL",
    "SRANDOM",
    "TERM",
    "TIMEFORMAT",
    "TMOUT",
    "TMPDIR",
    "TZ",
    "UID",
    "USER",
    "VISUAL",
];
