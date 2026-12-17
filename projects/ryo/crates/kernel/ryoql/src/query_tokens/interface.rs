//! Read operations, literals, operands and names.
use crate::query_syntax::types::Call;
use crate::query_syntax::types::ColumnReference;
use crate::query_syntax::types::WrittenApplied;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::BareWord;
use crate::query_tokens::types::Keyword;
use crate::query_tokens::types::Mark;
use crate::query_tokens::types::WrittenLiteral;
use ryo_relations::cells::types::Integer;

/// Read operations, literals, operands and names.
pub trait QueryTokensServicePort<'i, Cursor, Fault>: Send + Sync {
    /// One side of a comparison: a parameter, a text, a number, a function's call or a column.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid operand.
    fn operand(&self, input: &mut Cursor) -> Result<WrittenOperand, Fault>;
    /// `concat(a, b)`, `pascal(pkg)`: a function applied to operands.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid function.
    fn function(&self, input: &mut Cursor) -> Result<WrittenApplied, Fault>;
    /// `alias.column`, or `column`; a column is a word or a string.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid column reference.
    fn column_reference(&self, input: &mut Cursor) -> Result<ColumnReference, Fault>;
    /// `name(argument=value, ...)`.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid call.
    fn call(&self, input: &mut Cursor) -> Result<Call, Fault>;
    /// A whole number.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid number.
    fn number(&self, input: &mut Cursor) -> Result<Integer, Fault>;
    /// A word, or a string in quotes: how a column or a key is written.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid name or string.
    fn name_or_string(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// Borrow a quoted spelling until its owning AST field is known.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid quoted.
    fn quoted(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// Store a text literal in the returned AST.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid string.
    fn string(&self, input: &mut Cursor) -> Result<WrittenLiteral, Fault>;
    /// Letters, digits, `_` and `-`: `trait-files`, `max-lines`, `emit`.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid word.
    fn word(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// Compare only the expected spelling when alternatives try a keyword. A longer word
    /// with this prefix belongs to the next alternative, and must leave the stream untouched.
    fn keyword(&self, expected: Keyword) -> impl FnMut(&mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// A mark of more than one character.
    fn mark(&self, expected: Mark) -> impl FnMut(&mut Cursor) -> Result<BareWord<'i>, Fault>;
}
