//! The names of the `syntax` concept: comment delimiters, numeric base, configuration identity,
//! and the reasons no relation models punctuation, trivia, or unread text.

/// What opens a comment that runs to the end of the line.
pub(crate) const LINE_COMMENT_OPEN: &str = "//";

/// What opens a comment that closes with `*/`.
pub(crate) const BLOCK_COMMENT_OPEN: &str = "/*";

/// What closes a block comment.
pub(crate) const BLOCK_COMMENT_CLOSE: &str = "*/";

/// The base of every integer RFC 8259's grammar writes: it has no other.
pub(crate) const DECIMAL: i64 = 10;

/// The configuration identity of a parse that takes no configuration.
pub(crate) const NO_CONFIGURATION: &str = "";

/// A piece of punctuation.
#[cfg(test)]
pub(crate) const PUNCTUATION: &str = "a piece of punctuation: syntax between the things the relations read, which read the construct it belongs to";

/// A construct the relations read through its parts.
#[cfg(test)]
pub(crate) const THROUGH_PARTS: &str = "a construct the relations read through its parts: `entry` reads the name of a member and the value beside it";

/// White space.
#[cfg(test)]
pub(crate) const TRIVIA: &str =
    "white space between the things the relations read; `syntax_tree` holds it as it stands";

/// Text the parser could not read.
#[cfg(test)]
pub(crate) const UNREAD_TEXT: &str =
    "text the parser could not read as any token: `syntax_error` reads what the library said of it";

/// Why a string has no value: the library did not decode the string in this worker.
pub(crate) const UNDECODED: &str = "the library did not decode the string in this worker";
