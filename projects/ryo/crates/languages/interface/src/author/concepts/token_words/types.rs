//! Token spellings supplied by the syntax reader.
use core::ops::{Deref, DerefMut};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::NameText;

/// Reusable per-worker buffer holding interned token symbols in element order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenWordBuffer(pub Vec<Symbol>);

impl Deref for TokenWordBuffer {
    type Target = Vec<Symbol>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for TokenWordBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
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
    /// Borrowed source text.
    Text(NameText<'a>),
}
