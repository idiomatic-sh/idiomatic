//! Pure Bash specification constants, bounded storage retain caps, keyword/operator tokens, and built-in shell variables.

use super::types::{BashBytes, BashTextSlice, NodeIdx};
use ryo_language::Flag;

/// Provider identity digest for GNU Bash 3.2 dialect.
pub(super) const IDENTITY_BASH3: &str = "bash:flat_tree:version=Bash3";
/// Provider identity digest for GNU Bash 4.4 dialect.
pub(super) const IDENTITY_BASH4: &str = "bash:flat_tree:version=Bash4";
/// Provider identity digest for GNU Bash 5.2 dialect.
pub(super) const IDENTITY_BASH5: &str = "bash:flat_tree:version=Bash5";

/// Empty text constant.
pub(super) const EMPTY_TEXT: &str = "";
/// Canonical node prefix for `ExpressionKey`.
pub(super) const EXPR_KEY_NODE_OPEN: &str = "N(";
/// ANSI-C string literal prefix (`$'`).
pub(super) const ANSI_C_PREFIX: &str = "$'";

/// Binding category name for functions.
pub(super) const CAT_FUNCTION: &str = "function";
/// Binding category name for variables.
pub(super) const CAT_VARIABLE: &str = "variable";
/// Binding category name for function-local variables.
pub(super) const CAT_LOCAL: &str = "local";
/// Binding category name for exported variables.
pub(super) const CAT_EXPORT: &str = "export";
/// Binding category name for readonly variables.
pub(super) const CAT_READONLY: &str = "readonly";

/// Declaration keyword strings matched during binding analysis.
pub(super) const KW_EXPORT_STR: &str = "export";
/// `readonly` keyword string.
pub(super) const KW_READONLY_STR: &str = "readonly";
/// `local` keyword string.
pub(super) const KW_LOCAL_STR: &str = "local";
/// `declare` keyword string.
pub(super) const KW_DECLARE_STR: &str = "declare";
/// `typeset` keyword string.
pub(super) const KW_TYPESET_STR: &str = "typeset";

/// Operator string constants for facts and bindings.
pub(super) const OP_EQ_STR: &str = "=";
/// `:=` expansion assign operator string.
pub(super) const OP_COLON_EQ_STR: &str = ":=";
/// Unary `+` operator string.
pub(super) const OP_PLUS_STR: &str = "+";
/// Unary `-` operator string.
pub(super) const OP_MINUS_STR: &str = "-";
/// `++` operator string.
pub(super) const OP_PLUS_PLUS_STR: &str = "++";
/// `--` operator string.
pub(super) const OP_MINUS_MINUS_STR: &str = "--";

/// Test in O(1) whether `op` is a Bash arithmetic assignment operator (`=`, `+=`, `-=`, etc.).
#[inline]
pub(super) fn is_arith_assign_op(op: BashTextSlice<'_>) -> Flag {
    if matches!(
        op.0,
        "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "&=" | "|=" | "^=" | "**="
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Hexadecimal lowercase literal prefix.
pub(super) const HEX_LOWER: &str = "0x";
/// Hexadecimal uppercase literal prefix.
pub(super) const HEX_UPPER: &str = "0X";
/// Hexadecimal lowercase literal byte prefix.
pub(super) const HEX_LOWER_BYTES: &[u8] = b"0x";
/// Hexadecimal uppercase literal byte prefix.
pub(super) const HEX_UPPER_BYTES: &[u8] = b"0X";

/// Reserved keywords and multi-byte tokens used by the Bash parser.
pub(super) const KW_IF: BashBytes<'static> = BashBytes(b"if");
/// `then` keyword bytes.
pub(super) const KW_THEN: BashBytes<'static> = BashBytes(b"then");
/// `elif` keyword bytes.
pub(super) const KW_ELIF: BashBytes<'static> = BashBytes(b"elif");
/// `else` keyword bytes.
pub(super) const KW_ELSE: BashBytes<'static> = BashBytes(b"else");
/// `fi` keyword bytes.
pub(super) const KW_FI: BashBytes<'static> = BashBytes(b"fi");
/// `while` keyword bytes.
pub(super) const KW_WHILE: BashBytes<'static> = BashBytes(b"while");
/// `until` keyword bytes.
pub(super) const KW_UNTIL: BashBytes<'static> = BashBytes(b"until");
/// `for` keyword bytes.
pub(super) const KW_FOR: BashBytes<'static> = BashBytes(b"for");
/// `select` keyword bytes.
pub(super) const KW_SELECT: BashBytes<'static> = BashBytes(b"select");
/// `in` keyword bytes.
pub(super) const KW_IN: BashBytes<'static> = BashBytes(b"in");
/// `do` keyword bytes.
pub(super) const KW_DO: BashBytes<'static> = BashBytes(b"do");
/// `done` keyword bytes.
pub(super) const KW_DONE: BashBytes<'static> = BashBytes(b"done");
/// `case` keyword bytes.
pub(super) const KW_CASE: BashBytes<'static> = BashBytes(b"case");
/// `esac` keyword bytes.
pub(super) const KW_ESAC: BashBytes<'static> = BashBytes(b"esac");
/// `function` keyword bytes.
pub(super) const KW_FUNCTION: BashBytes<'static> = BashBytes(b"function");
/// `declare` keyword bytes.
pub(super) const KW_DECLARE: BashBytes<'static> = BashBytes(b"declare");
/// `typeset` keyword bytes.
pub(super) const KW_TYPESET: BashBytes<'static> = BashBytes(b"typeset");
/// `export` keyword bytes.
pub(super) const KW_EXPORT: BashBytes<'static> = BashBytes(b"export");
/// `readonly` keyword bytes.
pub(super) const KW_READONLY: BashBytes<'static> = BashBytes(b"readonly");
/// `local` keyword bytes.
pub(super) const KW_LOCAL: BashBytes<'static> = BashBytes(b"local");
/// `unset` keyword bytes.
pub(super) const KW_UNSET: BashBytes<'static> = BashBytes(b"unset");
/// `unsetenv` keyword bytes.
pub(super) const KW_UNSETENV: BashBytes<'static> = BashBytes(b"unsetenv");

/// Multi-byte operator and punctuation byte slices for the Bash parser.
pub(super) const TOK_DOUBLE_LPAREN: BashBytes<'static> = BashBytes(b"((");
/// `))` bytes.
pub(super) const TOK_DOUBLE_RPAREN: BashBytes<'static> = BashBytes(b"))");
/// `[[` bytes.
pub(super) const TOK_DOUBLE_LBRACKET: BashBytes<'static> = BashBytes(b"[[");
/// `]]` bytes.
pub(super) const TOK_DOUBLE_RBRACKET: BashBytes<'static> = BashBytes(b"]]");
/// `++` bytes.
pub(super) const TOK_DOUBLE_PLUS: BashBytes<'static> = BashBytes(b"++");
/// `--` bytes.
pub(super) const TOK_DOUBLE_MINUS: BashBytes<'static> = BashBytes(b"--");
/// `+=` bytes.
pub(super) const TOK_PLUS_EQ: BashBytes<'static> = BashBytes(b"+=");
/// `&&` bytes.
pub(super) const TOK_AND_AND: BashBytes<'static> = BashBytes(b"&&");
/// `||` bytes.
pub(super) const TOK_OR_OR: BashBytes<'static> = BashBytes(b"||");
/// `|&` bytes.
pub(super) const TOK_PIPE_AMP: BashBytes<'static> = BashBytes(b"|&");
/// `;;` bytes.
pub(super) const TOK_DOUBLE_SEMI: BashBytes<'static> = BashBytes(b";;");
/// `;&` bytes.
pub(super) const TOK_SEMI_AMP: BashBytes<'static> = BashBytes(b";&");
/// `;;&` bytes.
pub(super) const TOK_DOUBLE_SEMI_AMP: BashBytes<'static> = BashBytes(b";;&");
/// `=~` bytes.
pub(super) const TOK_EQ_TILDE: BashBytes<'static> = BashBytes(b"=~");
/// `==` bytes.
pub(super) const TOK_EQ_EQ: BashBytes<'static> = BashBytes(b"==");
/// `!=` bytes.
pub(super) const TOK_NOT_EQ: BashBytes<'static> = BashBytes(b"!=");
/// `-o` test OR bytes.
pub(super) const TOK_TEST_OR: BashBytes<'static> = BashBytes(b"-o");
/// `-a` test AND bytes.
pub(super) const TOK_TEST_AND: BashBytes<'static> = BashBytes(b"-a");
/// `\(` escaped paren bytes.
pub(super) const TOK_ESC_LPAREN: BashBytes<'static> = BashBytes(b"\\(");
/// `\)` escaped paren bytes.
pub(super) const TOK_ESC_RPAREN: BashBytes<'static> = BashBytes(b"\\)");
/// `\<` escaped lt bytes.
pub(super) const TOK_ESC_LT: BashBytes<'static> = BashBytes(b"\\<");
/// `\>` escaped gt bytes.
pub(super) const TOK_ESC_GT: BashBytes<'static> = BashBytes(b"\\>");
/// `//` bytes.
pub(super) const TOK_DOUBLE_SLASH: BashBytes<'static> = BashBytes(b"//");
/// `/#` bytes.
pub(super) const TOK_SLASH_HASH: BashBytes<'static> = BashBytes(b"/#");
/// `/%` bytes.
pub(super) const TOK_SLASH_PERCENT: BashBytes<'static> = BashBytes(b"/%");
/// `<<<` bytes.
pub(super) const TOK_HERESTRING: BashBytes<'static> = BashBytes(b"<<<");
/// `<<` bytes.
pub(super) const TOK_SHL: BashBytes<'static> = BashBytes(b"<<");
/// `&>>` bytes.
pub(super) const TOK_REDIR_BOTH_APPEND: BashBytes<'static> = BashBytes(b"&>>");
/// `<&-` bytes.
pub(super) const TOK_REDIR_IN_CLOSE: BashBytes<'static> = BashBytes(b"<&-");
/// `>&-` bytes.
pub(super) const TOK_REDIR_OUT_CLOSE: BashBytes<'static> = BashBytes(b">&-");
/// `&>` bytes.
pub(super) const TOK_REDIR_BOTH: BashBytes<'static> = BashBytes(b"&>");
/// `>>` bytes.
pub(super) const TOK_SHR: BashBytes<'static> = BashBytes(b">>");
/// `>|` bytes.
pub(super) const TOK_REDIR_CLOBBER: BashBytes<'static> = BashBytes(b">|");
/// `<&` bytes.
pub(super) const TOK_REDIR_IN_DUP: BashBytes<'static> = BashBytes(b"<&");
/// `>&` bytes.
pub(super) const TOK_REDIR_OUT_DUP: BashBytes<'static> = BashBytes(b">&");
/// `<>` bytes.
pub(super) const TOK_REDIR_RW: BashBytes<'static> = BashBytes(b"<>");
/// `..` brace-range separator bytes.
pub(super) const TOK_DOT_DOT: BashBytes<'static> = BashBytes(b"..");

/// Sentinel draft/flat node index meaning "absent".
pub(super) const NONE_NODE: NodeIdx = NodeIdx(u32::MAX);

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

/// Maximum retained byte capacity for the per-file `ExpressionKey` scratch buffer.
pub(super) const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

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
