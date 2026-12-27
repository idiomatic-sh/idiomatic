//! Token spellings supplied by the syntax reader.
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, NameText};

/// Reusable per-worker buffer holding interned token symbols in element order.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenWordBuffer(pub Vec<Symbol>);

impl TokenWordBuffer {
    /// Create an empty reusable token-word buffer.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

impl AsRef<[Symbol]> for TokenWordBuffer {
    fn as_ref(&self) -> &[Symbol] {
        &self.0
    }
}

impl From<Vec<Symbol>> for TokenWordBuffer {
    fn from(value: Vec<Symbol>) -> Self {
        Self(value)
    }
}

/// One slot is retained for each syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenWordSpelling<'a> {
    /// Element has no spelling.
    Omitted,
    /// A checked source range which can be interned without copying.
    Source(ByteSpan),
    /// Decoded text.
    Text(NameText<'a>),
}
