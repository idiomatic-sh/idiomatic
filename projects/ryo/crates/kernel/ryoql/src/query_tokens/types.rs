//! Query text, byte offsets, and lexical fault types.

mod conversions;

/// Borrowed UTF-8 query text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryView<'a>(&'a str);

/// Owned query text.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryText(pub(crate) Box<str>);

/// Owned word or string literal text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordText(pub(crate) Box<str>);

/// Typed byte offset in a query document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(usize);

/// Borrowed source word recognized by the lexer.
#[derive(Debug)]
pub struct BareWord<'i>(pub &'i str);

/// Whether another grammar alternative can be attempted on complete source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrammarFault {
    /// This production did not match.
    Backtrack,
    /// This production matched but the rest of it was malformed.
    Cut,
}
