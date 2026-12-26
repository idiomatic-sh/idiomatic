//! Lexical token primitives consumed by structural RyoQL parsing.
use crate::query_tokens::types::BareWord;
use ryo_relations::cells::types::Integer;

/// Read whole numbers, identifiers, and quoted strings from a query cursor.
pub trait QueryTokensServicePort<'i, Cursor, Fault>: Send + Sync {
    /// A whole integer literal (optionally negative).
    ///
    /// # Errors
    /// Reports a syntax fault if the cursor does not start a valid integer.
    fn number(&self, input: &mut Cursor) -> Result<Integer, Fault>;

    /// A bare word or a double-quoted string literal.
    ///
    /// # Errors
    /// Reports a syntax fault if the cursor does not start a valid name or string.
    fn name_or_string(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;

    /// A double-quoted string literal.
    ///
    /// # Errors
    /// Reports a syntax fault if the cursor does not start a valid quoted string.
    fn quoted(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;

    /// Letters, digits, `_`, and `-`.
    ///
    /// # Errors
    /// Reports a syntax fault if the cursor does not start a valid bare word.
    fn word(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
}
