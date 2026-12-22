//! Syntax tree properties, macro expansion policy and coverage reasons.

use ryo_language::PropertyId;

/// Numeric kind stored on a literal node (`integer` or `float`).
pub(crate) const NUMERIC_KIND: PropertyId = PropertyId(1_u16);
/// Base-10 digits of an integer or the binary64 spelling of a float.
pub(crate) const NUMERIC_VALUE: PropertyId = PropertyId(2_u16);
/// The type suffix written after a literal's digits such as `u8` or `f32`.
pub(crate) const NUMERIC_SUFFIX: PropertyId = PropertyId(3_u16);

/// The built-in macros whose arguments are never code: they read their tokens as text, a configuration predicate, a path or an
/// assembly template, so no expression in them is evaluated. The syntax port reads the token tree of a call of any other macro again
/// as the arguments it holds, and adds them under the call as an expansion.
pub(crate) const OPAQUE_MACROS: [&str; 20] = [
    "stringify",
    "concat",
    "concat_bytes",
    "concat_idents",
    "include",
    "include_str",
    "include_bytes",
    "env",
    "option_env",
    "cfg",
    "compile_error",
    "line",
    "column",
    "file",
    "module_path",
    "asm",
    "global_asm",
    "naked_asm",
    "trace_macros",
    "log_syntax",
];

/// A keyword.
#[cfg(test)]
pub(crate) const KEYWORD: &str =
    "a keyword: it introduces a construct, and the relations read the construct's own node";

/// An operator or a piece of punctuation.
#[cfg(test)]
pub(crate) const PUNCTUATION: &str =
    "an operator or a piece of punctuation: syntax between the things the relations read";

/// A token of the lexer.
#[cfg(test)]
pub(crate) const LEXICAL: &str = "a token of the lexer (delimiter, number, string, trivia) that the relations read through the node that holds it";

/// A node that is an expression.
#[cfg(test)]
pub(crate) const EXPRESSION: &str = "an expression: the relations read the references, calls and literals inside it, never the expression itself";

/// A node that is a pattern.
#[cfg(test)]
pub(crate) const PATTERN: &str =
    "a pattern: the relations read the names it binds as `defines`, never the pattern itself";

/// A node that is a type.
#[cfg(test)]
pub(crate) const TYPE: &str = "a type: the relations read the paths in it as references and the annotation as written, never the type itself";

/// A node that groups others of one kind.
#[cfg(test)]
pub(crate) const LIST: &str =
    "a list that only groups its elements, which the relations read themselves";

/// A node of inline assembly.
#[cfg(test)]
pub(crate) const ASSEMBLY: &str = "inline assembly, which no relation models";

/// A node that is a part of a construct.
#[cfg(test)]
pub(crate) const PART: &str =
    "a part of a construct, which the relations read through the construct's own node";

/// Four slashes start an ordinary line comment.
pub(crate) const PLAIN_LINE_PREFIX: &str = "////";

/// An ordinary line comment opener.
pub(crate) const LINE_OPEN: &str = "//";

/// An outer line documentation opener.
pub(crate) const OUTER_LINE_DOC: &str = "///";

/// An inner line documentation opener.
pub(crate) const INNER_LINE_DOC: &str = "//!";

/// Three stars start an ordinary block comment.
pub(crate) const PLAIN_BLOCK_PREFIX: &str = "/***";

/// An empty ordinary block comment.
pub(crate) const EMPTY_BLOCK: &str = "/**/";

/// An ordinary block comment opener.
pub(crate) const BLOCK_OPEN: &str = "/*";

/// An outer block documentation opener.
pub(crate) const OUTER_BLOCK_DOC: &str = "/**";

/// An inner block documentation opener.
pub(crate) const INNER_BLOCK_DOC: &str = "/*!";

/// A block comment terminator.
pub(crate) const BLOCK_CLOSE: &str = "*/";

/// What goes between two tokens of a name made of a file's tokens that white space or a comment parted.
pub(crate) const SPACE: &str = " ";

/// The phase every `syntax_error` row names: the parser found the error.
pub(crate) const PARSE_PHASE: &str = "parse";

/// The impact every `syntax_error` row names: the recovered tree is incomplete.
pub(crate) const INCOMPLETE_IMPACT: &str = "incomplete";

/// The code every `syntax_error` row names: the parser gives no code.
pub(crate) const UNSPECIFIED_CODE: &str = "unspecified";

/// The configuration identity of a parse that takes no configuration.
pub(crate) const NO_CONFIGURATION: &str = "";

/// A tree the parser could not read completely has no structural class a query could compare.
pub(crate) const SHAPES_INCOMPLETE: &str = "expression shapes require a complete syntax tree";

/// A numeric literal a compiler refuses (a digit outside its base, past 128 bits, a suffix naming no numeric type) has no value.
pub(crate) const NUMBER_UNREAD: &str = "a numeric literal the compiler refuses has no value";

/// What a byte that is not part of a character is read as: one byte the lexer reports, so the offsets of the rest do not move.
pub(crate) const UNREADABLE: char = '\u{1}';

/// Aggregate level for warning diagnostics.
pub(crate) const WARNINGS: &str = "warnings";
