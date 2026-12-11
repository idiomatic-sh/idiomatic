//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

/// The names of the built-in macros whose arguments are never code (`stringify!`, `concat!`, `env!`, `cfg!`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpaqueMacros<'a>(pub &'a [&'a str]);

/// Rust source, as the bytes of a file, borrowed: what the port reads into a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxSource<'a>(pub &'a [u8]);

/// Reusable scratch buffer for decoded string literals and formatted node properties.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TapeTexts(pub(crate) String);
