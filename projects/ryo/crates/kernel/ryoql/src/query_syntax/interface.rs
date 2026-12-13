//! Parse a step expression.
use super::types::{
    Condition, Expression, Filter, Join, JoinKey, QuerySource, Select, SelectColumn, WrittenTest,
};

/// Parse a step expression.
pub(crate) trait QueryExpressions<Cursor, Fault>: Send + Sync {
    /// The right side of a `let`: a `select` statement or an operation's call.
    fn expression(&self, input: &mut Cursor) -> Result<Expression, Fault>;
}
/// Supporting productions of this grammar.
pub(crate) trait SelectGrammar<Cursor, Fault>: QueryExpressions<Cursor, Fault> {
    /// `select columns from source join source on a = b where filters`.
    fn select(&self, input: &mut Cursor) -> Result<Select, Fault>;
    /// One column a `select` lists (a column, or a function applied to columns and texts), with the name it is renamed to
    /// when it has one.
    fn select_column(&self, input: &mut Cursor) -> Result<SelectColumn, Fault>;
    /// `"relation"` or `step`, then an optional `as alias`.
    fn source(&self, input: &mut Cursor) -> Result<QuerySource, Fault>;
    /// ` join source on a = b and c = d`.
    fn join(&self, input: &mut Cursor) -> Result<Join, Fault>;
    /// `a = b`.
    fn join_key(&self, input: &mut Cursor) -> Result<JoinKey, Fault>;
    /// An omitted `where` imposes no constraints. A written `where` requires a condition.
    fn filters(&self, input: &mut Cursor) -> Result<Vec<Condition>, Fault>;
    /// `a or b and c`: the alternatives `or` separates, each a conjunction, so `and` binds tighter than `or`.
    fn condition(&self, input: &mut Cursor) -> Result<Vec<Vec<Condition>>, Fault>;
    /// `a and b`: conditions that all hold; a group in parentheses with no `or` is read as its conditions.
    fn conjunction(&self, input: &mut Cursor) -> Result<Vec<Condition>, Fault>;
    /// `not` a factor, `(a or b)`, a condition in parentheses, a membership in a written list, or one filter.
    fn factor(&self, input: &mut Cursor) -> Result<Vec<Condition>, Fault>;
    /// `left in ["a", "b"]` and `left not in ["a", "b"]`: membership in a list the query writes, where a list parameter is
    /// accepted. It is read as the comparisons that say it: `in` as one alternative for each written value, as `left = "a" or
    /// left = "b"` is, and `not in` as a `!=` for each. A list has one value at least.
    fn written_membership(&self, input: &mut Cursor) -> Result<Vec<Condition>, Fault>;
    /// One condition of a `where`: a glob, a comparison of texts or numbers, or a test of two operands.
    fn filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// `starts_with(text, prefix)` and `ends_with(text, suffix)`.
    fn affix_filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// `float_text_gte(left, right)`.
    fn float_text_filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// `numeric_gte(left, right)`.
    fn numeric_filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// `integer_successor(left, right)`.
    fn integer_successor_filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// `glob_any(left, right)` and `not glob_any(left, right)`.
    fn glob_filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// `left = right`, `left in right`, and the rest of the comparisons.
    fn comparison_filter(&self, input: &mut Cursor) -> Result<Filter, Fault>;
    /// The test a comparison makes, by its mark: `!=`, `<=`, `>=`, `=`, `<` or `>`.
    fn test(&self, input: &mut Cursor) -> Result<WrittenTest, Fault>;
}
