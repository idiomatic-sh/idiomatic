//! Checked movement through a source document.
use super::types::{ByteOffset, GrammarFault, QueryText, QueryView, WordText};
/// A position within the original source. The suffix always ends at the end of the source.
#[derive(Clone, Copy, Debug)]
pub struct QueryCursor<'i> {
    /// Complete source text used to compute offsets.
    pub(crate) original: QueryView<'i>,
    /// Absolute UTF-8 byte offset of the next token.
    pub(crate) position: ByteOffset,
}

/// Advance by the specified byte count while retaining absolute spans in the original source.
impl<'i> TryFrom<(QueryCursor<'i>, ByteOffset)> for QueryCursor<'i> {
    type Error = GrammarFault;
    fn try_from((cursor, amount): (Self, ByteOffset)) -> Result<Self, Self::Error> {
        let position = usize::from(cursor.position)
            .checked_add(usize::from(amount))
            .ok_or(GrammarFault::Cut)?;
        if !<&str>::from(cursor.original).is_char_boundary(position) {
            return Err(GrammarFault::Cut);
        }
        Ok(Self {
            position: position.into(),
            ..cursor
        })
    }
}

impl From<String> for QueryText {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for QueryText {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for WordText {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for WordText {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
