//! The names of the `syntax` concept: declaration markers and configuration identity.

/// The delim-token that opens a declaration's importance, `!` of `!important`.
pub(crate) const BANG: &str = "!";

/// The ident-token of a declaration's importance, matched in any case.
pub(crate) const IMPORTANT: &str = "important";

/// The configuration identity of a parse that takes no configuration.
pub(crate) const NO_CONFIGURATION: &str = "";

/// Text the parser could not read.
#[cfg(test)]
pub(crate) const UNREAD_TEXT: &str = "bytes that are not UTF-8, which the parser cannot read: `syntax_error` reads what the language said of them";
