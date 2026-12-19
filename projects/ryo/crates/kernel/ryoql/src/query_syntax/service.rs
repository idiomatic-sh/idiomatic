//! Read queries, projections, joins and filter expressions.
use super::interface::QuerySyntaxServicePort;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::ColumnReference;
use crate::query_syntax::types::WrittenApplied;
use crate::query_syntax::types::{
    Columns, Condition, Expression, Filter, Join, JoinKey, Joining, QuerySource, Renaming, Select,
    SelectColumn, SelectedValue, SourceReference, WrittenOperand, WrittenTest,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::BareWord;
use crate::query_tokens::types::GrammarFault;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::{
    Keyword, Mark, ParsedSpan, SourceExtent, StepIdentified, StepName, StepSpelling,
    WrittenRelation,
};
use crate::ryo_ql_syntax::constants as ryo_ql_syntax_constants;
use instrumentation::Instruments;
use ryo_operators::compare::types::{AliasName, SourceAlias};
use ryo_relations::cells::types::Integer;
use ryo_table::table::types::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::combinator;
use winnow::prelude::*;
use winnow::stream::LocatingSlice;

/// The conditions the alternatives of an `or` make: those of the one alternative, or one condition that any of them holds.
fn conditions_of(mut alternatives: Vec<Vec<Condition>>) -> Vec<Condition> {
    if alternatives.len() == 1 {
        alternatives.pop().unwrap_or_default()
    } else {
        vec![Condition::Any(alternatives)]
    }
}

/// Parse a step expression.
#[derive(Debug)]
pub(super) struct QuerySyntaxService<D> {
    /// Grammar components selected at construction.
    readers: D,
}
/// Retained grammar collaborators.
#[derive(Debug)]
pub(super) struct QuerySyntaxReaders<Tokens, I> {
    /// Lexical grammar.
    tokens: Tokens,
    /// Root-selected instrumentation.
    instruments: I,
}
impl<Tokens, I: Instruments> QuerySyntaxService<QuerySyntaxReaders<Tokens, I>> {
    /// Bind the token grammar used by calls and select expressions.
    #[must_use = "use this reader for syntax operations"]
    pub(super) const fn new(tokens: Tokens, instruments: I) -> Self {
        Self {
            readers: QuerySyntaxReaders {
                tokens,
                instruments,
            },
        }
    }
}
impl<'i, Tokens: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>, I: Instruments>
    QuerySyntaxServicePort<QueryCursor<'i>, GrammarFault>
    for QuerySyntaxService<QuerySyntaxReaders<Tokens, I>>
{
    fn expression(&self, input: &mut QueryCursor<'i>) -> Result<Expression, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.parse_expression(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
}
impl<Tokens: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>, I: Instruments>
    QuerySyntaxService<QuerySyntaxReaders<Tokens, I>>
{
    /// The right side of a `let`: a `select` statement or an operation's call.
    fn parse_expression(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Expression> {
        let parse_select = |cursor: &mut LocatingSlice<_>| self.select(cursor);
        let point = concat!(module_path!(), stringify!(::expression)).into();
        self.readers.instruments.measure(point, || {
            combinator::alt((
                parse_select.map(Expression::Select),
                (self.call()).map(Expression::Call),
            ))
            .parse_next(input)
        })
    }
    /// `select columns from source join source on a = b where filters`.
    fn select(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Select> {
        let parse_select_column = |cursor: &mut LocatingSlice<_>| self.select_column(cursor);
        let parse_join = |cursor: &mut LocatingSlice<_>| self.join(cursor);
        (self.keyword(Keyword::Select), multispace1)
            .void()
            .parse_next(input)?;
        let columns = combinator::alt((
            '*'.map(|_| Columns::Every),
            combinator::separated(1.., parse_select_column, (multispace0, ',', multispace0))
                .map(Columns::Listed),
        ))
        .parse_next(input)?;
        (multispace1, self.keyword(Keyword::From), multispace1)
            .void()
            .parse_next(input)?;
        let from = self.source(input)?;
        let join = combinator::opt(parse_join)
            .parse_next(input)?
            .map_or(Joining::Alone, Joining::Joined);
        let filters = self.filters(input)?;
        Ok(Select {
            columns,
            from,
            join,
            filters,
        })
    }
    /// One column a `select` lists (a column, or a function applied to columns and texts), with the name it is renamed to when it has one.
    fn select_column(&self, input: &mut LocatingSlice<&str>) -> ModalResult<SelectColumn> {
        let parse_function = self.function();
        let parse_number = self.number();
        let parse_column_reference = self.column_reference();
        let parse_name_or_string = self.name_or_string();
        let column = combinator::alt((
            parse_function.map(SelectedValue::Applied),
            parse_number.map(|value| SelectedValue::Constant(WrittenOperand::Number(value))),
            parse_column_reference.map(SelectedValue::Column),
        ))
        .parse_next(input)?;
        let rename = combinator::opt(combinator::preceded(
            (multispace1, self.keyword(Keyword::As), multispace1),
            parse_name_or_string.map(|name| ColumnName::from(String::from(name.0))),
        ))
        .parse_next(input)?
        .map_or(Renaming::Unchanged, Renaming::Renamed);
        Ok(SelectColumn { column, rename })
    }
    /// Source document declaring the import.
    fn source(&self, input: &mut LocatingSlice<&str>) -> ModalResult<QuerySource> {
        let parse_quoted = self.quoted();
        let parse_word = self.word();
        let ((reference, alias), span) = (
            combinator::alt((
                parse_quoted
                    .map(|name| SourceReference::Relation(WrittenRelation(Box::from(name.0)))),
                parse_word.map(|name| {
                    SourceReference::Step(StepName(
                        StepSpelling(name.0.into()),
                        StepIdentified::Unassigned,
                    ))
                }),
            )),
            combinator::opt(combinator::preceded(
                (multispace1, self.keyword(Keyword::As), multispace1),
                parse_word,
            )),
        )
            .with_span()
            .parse_next(input)?;
        Ok(QuerySource {
            reference,
            alias: alias.map_or(SourceAlias::Unwritten, |alias| {
                SourceAlias::Written(AliasName::from(alias.0.to_owned()))
            }),
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// ` join source on a = b and c = d`.
    fn join(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Join> {
        let parse_join_key = |cursor: &mut LocatingSlice<_>| self.join_key(cursor);
        (multispace1, self.keyword(Keyword::Join), multispace1)
            .void()
            .parse_next(input)?;
        let source = self.source(input)?;
        (multispace1, self.keyword(Keyword::On), multispace1)
            .void()
            .parse_next(input)?;
        let on = combinator::separated(
            1..,
            parse_join_key,
            (multispace1, self.keyword(Keyword::And), multispace1),
        )
        .parse_next(input)?;
        Ok(Join { source, on })
    }
    /// `a = b`.
    fn join_key(&self, input: &mut LocatingSlice<&str>) -> ModalResult<JoinKey> {
        let left = self.column_reference()(input)?;
        (multispace0, '=', multispace0).void().parse_next(input)?;
        let right = self.column_reference()(input)?;
        Ok(JoinKey { left, right })
    }
    /// An omitted `where` imposes no constraints. A written `where` requires a condition.
    fn filters(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Vec<Condition>> {
        let parse_condition = |cursor: &mut LocatingSlice<_>| self.condition(cursor);
        if combinator::opt((multispace1, self.keyword(Keyword::Where)))
            .parse_next(input)?
            .is_none()
        {
            return Ok(Vec::new());
        }
        combinator::cut_err(combinator::preceded(multispace1, parse_condition))
            .map(conditions_of)
            .parse_next(input)
    }
    /// `a or b and c`: the alternatives `or` separates, each a conjunction, so `and` binds tighter than `or`.
    fn condition(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Vec<Vec<Condition>>> {
        let parse_conjunction = |cursor: &mut LocatingSlice<_>| self.conjunction(cursor);
        combinator::separated(
            1..,
            parse_conjunction,
            (multispace1, self.keyword(Keyword::Or), multispace1),
        )
        .parse_next(input)
    }
    /// `a and b`: conditions that all hold; a group in parentheses with no `or` is read as its conditions.
    fn conjunction(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Vec<Condition>> {
        let parse_factor = |cursor: &mut LocatingSlice<_>| self.factor(cursor);
        let factors: Vec<Vec<Condition>> = combinator::separated(
            1..,
            parse_factor,
            (multispace1, self.keyword(Keyword::And), multispace1),
        )
        .parse_next(input)?;
        Ok(factors.into_iter().flatten().collect())
    }
    /// `not` a factor, `(a or b)`, a condition in parentheses, a membership in a written list, or one filter.
    fn factor(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Vec<Condition>> {
        let parse_condition = |cursor: &mut LocatingSlice<_>| self.condition(cursor);
        let parse_written_membership =
            |cursor: &mut LocatingSlice<_>| self.written_membership(cursor);
        let parse_filter = |cursor: &mut LocatingSlice<_>| self.filter(cursor);
        let parse_factor = |cursor: &mut LocatingSlice<_>| self.factor(cursor);
        combinator::alt((
            combinator::delimited(('(', multispace0), parse_condition, (multispace0, ')'))
                .map(conditions_of),
            parse_written_membership,
            parse_filter.map(|test| vec![Condition::Test(test)]),
            // The named negative glob test is a filter in its own right.
            combinator::preceded((self.keyword(Keyword::Not), multispace1), parse_factor)
                .map(|negated| vec![Condition::Not(negated)]),
        ))
        .parse_next(input)
    }
    /// `left in ["a", "b"]` and `left not in ["a", "b"]`: membership in a list the query writes, where a list parameter is accepted. It is read as the comparisons that say it: `in` as one alternative for each written value, as `left = "a" or left = "b"` is, and `not in` as a `!=` for each. A list has one value at least.
    fn written_membership(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Vec<Condition>> {
        let parse_operand = self.operand();
        let parse_string = self.string();
        let parse_number = self.number();
        let ((left, test, values), span) = (
            combinator::terminated(parse_operand, multispace1),
            combinator::alt((
                (
                    self.keyword(Keyword::Not),
                    multispace1,
                    self.keyword(Keyword::In),
                )
                    .value(WrittenTest::NotEqual),
                self.keyword(Keyword::In).value(WrittenTest::Equal),
            )),
            combinator::preceded(
                (multispace0, '[', multispace0),
                combinator::cut_err(combinator::terminated(
                    combinator::separated(
                        1..,
                        combinator::alt((
                            parse_string.map(WrittenOperand::Text),
                            parse_number.map(WrittenOperand::Number),
                        )),
                        (multispace0, ',', multispace0),
                    ),
                    (multispace0, combinator::opt((',', multispace0)), ']'),
                )),
            ),
        )
            .with_span()
            .parse_next(input)?;
        let values: Vec<WrittenOperand> = values;
        let tests = values.into_iter().map(|right| {
            Condition::Test(Filter {
                left: left.clone(),
                test,
                right,
                span: ParsedSpan::from(SourceExtent(span.clone())).0,
            })
        });
        Ok(if test == WrittenTest::Equal {
            conditions_of(tests.map(|condition| vec![condition]).collect())
        } else {
            tests.collect()
        })
    }
    /// One condition of a `where`: a glob, a comparison of texts or numbers, or a test of two operands.
    fn filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_glob_filter = |cursor: &mut LocatingSlice<_>| self.glob_filter(cursor);
        let parse_float_text_filter =
            |cursor: &mut LocatingSlice<_>| self.float_text_filter(cursor);
        let parse_numeric_filter = |cursor: &mut LocatingSlice<_>| self.numeric_filter(cursor);
        let parse_integer_successor_filter =
            |cursor: &mut LocatingSlice<_>| self.integer_successor_filter(cursor);
        let parse_affix_filter = |cursor: &mut LocatingSlice<_>| self.affix_filter(cursor);
        let parse_comparison_filter =
            |cursor: &mut LocatingSlice<_>| self.comparison_filter(cursor);
        combinator::alt((
            parse_glob_filter,
            parse_float_text_filter,
            parse_numeric_filter,
            parse_integer_successor_filter,
            parse_affix_filter,
            parse_comparison_filter,
        ))
        .parse_next(input)
    }
    /// `starts_with(text, prefix)` and `ends_with(text, suffix)`.
    fn affix_filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_operand = self.operand();
        let ((test, left, right), span) = (
            combinator::terminated(
                combinator::alt((
                    self.keyword(Keyword::NaturalLt)
                        .value(WrittenTest::NaturalLessThan),
                    self.keyword(Keyword::StartsWith)
                        .value(WrittenTest::StartsWith),
                    self.keyword(Keyword::Matches).value(WrittenTest::Matches),
                    self.keyword(Keyword::EndsWith).value(WrittenTest::EndsWith),
                )),
                (multispace0, '(', multispace0),
            ),
            combinator::terminated(parse_operand, (multispace0, ',', multispace0)),
            combinator::terminated(parse_operand, (multispace0, ')')),
        )
            .with_span()
            .parse_next(input)?;
        Ok(Filter {
            left,
            test,
            right,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `float_text_gte(left, right)`.
    fn float_text_filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_operand = self.operand();
        let ((left, right), span) = (
            combinator::preceded(
                (
                    self.keyword(Keyword::FloatTextGte),
                    multispace0,
                    '(',
                    multispace0,
                ),
                combinator::terminated(parse_operand, (multispace0, ',', multispace0)),
            ),
            combinator::terminated(parse_operand, (multispace0, ')')),
        )
            .with_span()
            .parse_next(input)?;
        Ok(Filter {
            left,
            test: WrittenTest::FloatTextGreaterThanOrEqual,
            right,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `numeric_gte(left, right)`.
    fn numeric_filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_operand = self.operand();
        let ((left, right), span) = (
            combinator::preceded(
                (
                    self.keyword(Keyword::NumericGte),
                    multispace0,
                    '(',
                    multispace0,
                ),
                combinator::terminated(parse_operand, (multispace0, ',', multispace0)),
            ),
            combinator::terminated(parse_operand, (multispace0, ')')),
        )
            .with_span()
            .parse_next(input)?;
        Ok(Filter {
            left,
            test: WrittenTest::NumericGreaterThanOrEqual,
            right,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `integer_successor(left, right)`.
    fn integer_successor_filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_operand = self.operand();
        let ((left, right), span) = (
            combinator::preceded(
                (
                    self.keyword(Keyword::IntegerSuccessor),
                    multispace0,
                    '(',
                    multispace0,
                ),
                combinator::terminated(parse_operand, (multispace0, ',', multispace0)),
            ),
            combinator::terminated(parse_operand, (multispace0, ')')),
        )
            .with_span()
            .parse_next(input)?;
        Ok(Filter {
            left,
            test: WrittenTest::IntegerSuccessor,
            right,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `glob_any(left, right)` and `not glob_any(left, right)`.
    fn glob_filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_operand = self.operand();
        let ((negated, left, right), span) = (
            combinator::opt((self.keyword(Keyword::Not), multispace1)).map(|not| not.is_some()),
            combinator::preceded(
                (
                    self.keyword(Keyword::GlobAny),
                    multispace0,
                    '(',
                    multispace0,
                ),
                combinator::terminated(parse_operand, (multispace0, ',', multispace0)),
            ),
            combinator::terminated(parse_operand, (multispace0, ')')),
        )
            .with_span()
            .parse_next(input)?;
        Ok(Filter {
            left,
            test: if negated {
                WrittenTest::NotGlobAny
            } else {
                WrittenTest::GlobAny
            },
            right,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `left = right`, `left in right`, and the rest of the comparisons.
    fn comparison_filter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Filter> {
        let parse_operand = self.operand();
        let parse_test = |cursor: &mut LocatingSlice<_>| self.test(cursor);
        let ((left, test, right), span) = (
            combinator::terminated(parse_operand, multispace0),
            combinator::terminated(parse_test, multispace0),
            // Once a test is read, only its right side can follow: a failure here is reported where the side begins, not at the start of
            // the statement.
            combinator::cut_err(parse_operand),
        )
            .with_span()
            .parse_next(input)?;
        Ok(Filter {
            left,
            test,
            right,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// The test a comparison makes, by its mark: `!=`, `<=`, `>=`, `=`, `<` or `>`.
    fn test(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenTest> {
        combinator::alt((
            self.mark(Mark::Different).value(WrittenTest::NotEqual),
            self.mark(Mark::AtMost).value(WrittenTest::LessThanOrEqual),
            self.mark(Mark::AtLeast)
                .value(WrittenTest::GreaterThanOrEqual),
            '='.value(WrittenTest::Equal),
            '<'.value(WrittenTest::LessThan),
            '>'.value(WrittenTest::GreaterThan),
            (
                self.keyword(Keyword::Not),
                multispace1,
                self.keyword(Keyword::In),
            )
                .value(WrittenTest::NotIn),
            self.keyword(Keyword::In).value(WrittenTest::In),
        ))
        .parse_next(input)
    }

    /// Read a call using the selected lexical grammar.
    fn call<'i>(&self) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<Call> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.call(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a column reference using the selected lexical grammar.
    fn column_reference<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<ColumnReference> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.column_reference(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a function using the selected lexical grammar.
    fn function<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<WrittenApplied> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.function(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a keyword using the selected lexical grammar.
    fn keyword<'i>(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.keyword(expected)(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a mark using the selected lexical grammar.
    fn mark<'i>(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.mark(expected)(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a name or string using the selected lexical grammar.
    fn name_or_string<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.name_or_string(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a number using the selected lexical grammar.
    fn number<'i>(&self) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<Integer> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.number(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a operand using the selected lexical grammar.
    fn operand<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<WrittenOperand> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.operand(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a quoted using the selected lexical grammar.
    fn quoted<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.quoted(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a string using the selected lexical grammar.
    fn string<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<WrittenLiteral> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.string(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }

    /// Read a word using the selected lexical grammar.
    fn word<'i>(
        &self,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> + Copy {
        move |input| {
            let mut at = QueryCursor::from(*input);
            let result = self.readers.tokens.word(&mut at);
            ryo_ql_syntax_constants::advance(input, at, result)
        }
    }
}
