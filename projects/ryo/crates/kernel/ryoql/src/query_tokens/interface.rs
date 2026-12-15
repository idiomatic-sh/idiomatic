//! Read operations, literals, operands and names.
use super::types::{BareWord, WrittenLiteral, WrittenParameter};
use crate::query_syntax::types::{
    Argument, ArgumentValue, Call, ColumnReference, WrittenApplied, WrittenOperand,
};
use crate::ryo_ql_syntax::constants::{Keyword, Mark};
use ryo_relations::cells::types::Integer;

/// Read operations, literals, operands and names.
pub(crate) trait QueryTokens<'i, Cursor, Fault>: Send + Sync {
    /// One side of a comparison: a parameter, a text, a number, a function's call or a column.
    fn operand(&self, input: &mut Cursor) -> Result<WrittenOperand, Fault>;
    /// `concat(a, b)`, `pascal(pkg)`: a function applied to operands.
    fn function(&self, input: &mut Cursor) -> Result<WrittenApplied, Fault>;
    /// `alias.column`, or `column`; a column is a word or a string.
    fn column_reference(&self, input: &mut Cursor) -> Result<ColumnReference, Fault>;
    /// `name(argument=value, ...)`.
    fn call(&self, input: &mut Cursor) -> Result<Call, Fault>;
    /// A whole number.
    fn number(&self, input: &mut Cursor) -> Result<Integer, Fault>;
    /// A word, or a string in quotes: how a column or a key is written.
    fn name_or_string(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// Borrow a quoted spelling until its owning AST field is known.
    fn quoted(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// Store a text literal in the returned AST.
    fn string(&self, input: &mut Cursor) -> Result<WrittenLiteral, Fault>;
    /// Letters, digits, `_` and `-`: `trait-files`, `max-lines`, `emit`.
    fn word(&self, input: &mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// Compare only the expected spelling when alternatives try a keyword. A longer word
    /// with this prefix belongs to the next alternative, and must leave the stream untouched.
    fn keyword(&self, expected: Keyword) -> impl FnMut(&mut Cursor) -> Result<BareWord<'i>, Fault>;
    /// A mark of more than one character.
    fn mark(&self, expected: Mark) -> impl FnMut(&mut Cursor) -> Result<BareWord<'i>, Fault>;
}
/// Supporting productions of this grammar.
pub(crate) trait CallArgumentGrammar<'i, Cursor, Fault>:
    QueryTokens<'i, Cursor, Fault>
{
    /// One named argument of a call, `name = value` or `name: value`.
    fn argument(&self, input: &mut Cursor) -> Result<Argument, Fault>;
    /// The value of an argument: a text, a number, a parameter, a list, a map or a word.
    fn value(&self, input: &mut Cursor) -> Result<ArgumentValue, Fault>;
    /// `$name`.
    fn parameter(&self, input: &mut Cursor) -> Result<WrittenParameter, Fault>;
}
