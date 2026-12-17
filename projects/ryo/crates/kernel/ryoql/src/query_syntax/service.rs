//! Read queries, projections, joins and filter expressions.
use super::interface::QuerySyntaxServicePort;
use crate::query_syntax::types::{
    Columns, Condition, Expression, Filter, Join, JoinKey, Joining, QuerySource, Renaming, Select,
    SelectColumn, SelectedValue, SourceReference, WrittenOperand, WrittenTest,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::types::{
    Keyword, Mark, QueryGrammar, SourceExtent, StepIdentified, StepName, StepSpelling,
    WrittenRelation,
};
use instrumentation::Instruments;
use ryo_operators::compare::types::{AliasName, SourceAlias};
use ryo_table::table::types::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::combinator;
use winnow::error::{ContextError, ErrMode};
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
impl<
    'i,
    Tokens: for<'s> QueryTokensServicePort<'s, LocatingSlice<&'s str>, ErrMode<ContextError>>,
    I: Instruments,
> QuerySyntaxServicePort<LocatingSlice<&'i str>, ErrMode<ContextError>>
    for QuerySyntaxService<QuerySyntaxReaders<Tokens, I>>
{
    fn expression(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Expression> {
        let parse_select = |cursor: &mut LocatingSlice<_>| self.select(cursor);
        let point = concat!(module_path!(), stringify!(::expression)).into();
        self.readers.instruments.measure(point, || {
            combinator::alt((
                parse_select.map(Expression::Select),
                (|cursor: &mut LocatingSlice<_>| self.readers.tokens.call(cursor))
                    .map(Expression::Call),
            ))
            .parse_next(input)
        })
    }
}
impl<
    Tokens: for<'i> QueryTokensServicePort<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>,
    I: Instruments,
> QuerySyntaxService<QuerySyntaxReaders<Tokens, I>>
{
    fn select<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Select> {
        let parse_select_column = |cursor: &mut LocatingSlice<_>| self.select_column(cursor);
        let parse_join = |cursor: &mut LocatingSlice<_>| self.join(cursor);
        (self.readers.tokens.keyword(Keyword::Select), multispace1)
            .void()
            .parse_next(input)?;
        let columns = combinator::alt((
            '*'.map(|_| Columns::Every),
            combinator::separated(1.., parse_select_column, (multispace0, ',', multispace0))
                .map(Columns::Listed),
        ))
        .parse_next(input)?;
        (
            multispace1,
            self.readers.tokens.keyword(Keyword::From),
            multispace1,
        )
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
    fn select_column<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<SelectColumn> {
        let parse_function = |cursor: &mut LocatingSlice<_>| self.readers.tokens.function(cursor);
        let parse_number = |cursor: &mut LocatingSlice<_>| self.readers.tokens.number(cursor);
        let parse_column_reference =
            |cursor: &mut LocatingSlice<_>| self.readers.tokens.column_reference(cursor);
        let parse_name_or_string =
            |cursor: &mut LocatingSlice<_>| self.readers.tokens.name_or_string(cursor);
        let column = combinator::alt((
            parse_function.map(SelectedValue::Applied),
            parse_number.map(|value| SelectedValue::Constant(WrittenOperand::Number(value))),
            parse_column_reference.map(SelectedValue::Column),
        ))
        .parse_next(input)?;
        let rename = combinator::opt(combinator::preceded(
            (
                multispace1,
                self.readers.tokens.keyword(Keyword::As),
                multispace1,
            ),
            parse_name_or_string.map(|name| ColumnName::from(String::from(name.0))),
        ))
        .parse_next(input)?
        .map_or(Renaming::Unchanged, Renaming::Renamed);
        Ok(SelectColumn { column, rename })
    }
    fn source<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<QuerySource> {
        let parse_quoted = |cursor: &mut LocatingSlice<_>| self.readers.tokens.quoted(cursor);
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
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
                (
                    multispace1,
                    self.readers.tokens.keyword(Keyword::As),
                    multispace1,
                ),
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
            span: SourceExtent(span).into(),
        })
    }
    fn join<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Join> {
        let parse_join_key = |cursor: &mut LocatingSlice<_>| self.join_key(cursor);
        (
            multispace1,
            self.readers.tokens.keyword(Keyword::Join),
            multispace1,
        )
            .void()
            .parse_next(input)?;
        let source = self.source(input)?;
        (
            multispace1,
            self.readers.tokens.keyword(Keyword::On),
            multispace1,
        )
            .void()
            .parse_next(input)?;
        let on = combinator::separated(
            1..,
            parse_join_key,
            (
                multispace1,
                self.readers.tokens.keyword(Keyword::And),
                multispace1,
            ),
        )
        .parse_next(input)?;
        Ok(Join { source, on })
    }
    fn join_key<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<JoinKey> {
        let left = self.readers.tokens.column_reference(input)?;
        (multispace0, '=', multispace0).void().parse_next(input)?;
        let right = self.readers.tokens.column_reference(input)?;
        Ok(JoinKey { left, right })
    }
    fn filters<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Vec<Condition>> {
        let parse_condition = |cursor: &mut LocatingSlice<_>| self.condition(cursor);
        if combinator::opt((multispace1, self.readers.tokens.keyword(Keyword::Where)))
            .parse_next(input)?
            .is_none()
        {
            return Ok(Vec::new());
        }
        combinator::cut_err(combinator::preceded(multispace1, parse_condition))
            .map(conditions_of)
            .parse_next(input)
    }
    fn condition<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<Vec<Vec<Condition>>> {
        let parse_conjunction = |cursor: &mut LocatingSlice<_>| self.conjunction(cursor);
        combinator::separated(
            1..,
            parse_conjunction,
            (
                multispace1,
                self.readers.tokens.keyword(Keyword::Or),
                multispace1,
            ),
        )
        .parse_next(input)
    }
    fn conjunction<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Vec<Condition>> {
        let parse_factor = |cursor: &mut LocatingSlice<_>| self.factor(cursor);
        let factors: Vec<Vec<Condition>> = combinator::separated(
            1..,
            parse_factor,
            (
                multispace1,
                self.readers.tokens.keyword(Keyword::And),
                multispace1,
            ),
        )
        .parse_next(input)?;
        Ok(factors.into_iter().flatten().collect())
    }
    fn factor<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Vec<Condition>> {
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
            combinator::preceded(
                (self.readers.tokens.keyword(Keyword::Not), multispace1),
                parse_factor,
            )
            .map(|negated| vec![Condition::Not(negated)]),
        ))
        .parse_next(input)
    }
    fn written_membership<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<Vec<Condition>> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
        let parse_string = |cursor: &mut LocatingSlice<_>| self.readers.tokens.string(cursor);
        let parse_number = |cursor: &mut LocatingSlice<_>| self.readers.tokens.number(cursor);
        let ((left, test, values), span) = (
            combinator::terminated(parse_operand, multispace1),
            combinator::alt((
                (
                    self.readers.tokens.keyword(Keyword::Not),
                    multispace1,
                    self.readers.tokens.keyword(Keyword::In),
                )
                    .value(WrittenTest::NotEqual),
                self.readers
                    .tokens
                    .keyword(Keyword::In)
                    .value(WrittenTest::Equal),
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
                span: SourceExtent(span.clone()).into(),
            })
        });
        Ok(if test == WrittenTest::Equal {
            conditions_of(tests.map(|condition| vec![condition]).collect())
        } else {
            tests.collect()
        })
    }
    fn filter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Filter> {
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
    fn affix_filter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Filter> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
        let ((test, left, right), span) = (
            combinator::terminated(
                combinator::alt((
                    self.readers
                        .tokens
                        .keyword(Keyword::NaturalLt)
                        .value(WrittenTest::NaturalLessThan),
                    self.readers
                        .tokens
                        .keyword(Keyword::StartsWith)
                        .value(WrittenTest::StartsWith),
                    self.readers
                        .tokens
                        .keyword(Keyword::Matches)
                        .value(WrittenTest::Matches),
                    self.readers
                        .tokens
                        .keyword(Keyword::EndsWith)
                        .value(WrittenTest::EndsWith),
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
            span: SourceExtent(span).into(),
        })
    }
    fn float_text_filter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Filter> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
        let ((left, right), span) = (
            combinator::preceded(
                (
                    self.readers.tokens.keyword(Keyword::FloatTextGte),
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
            span: SourceExtent(span).into(),
        })
    }
    fn numeric_filter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Filter> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
        let ((left, right), span) = (
            combinator::preceded(
                (
                    self.readers.tokens.keyword(Keyword::NumericGte),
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
            span: SourceExtent(span).into(),
        })
    }
    fn integer_successor_filter<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<Filter> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
        let ((left, right), span) = (
            combinator::preceded(
                (
                    self.readers.tokens.keyword(Keyword::IntegerSuccessor),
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
            span: SourceExtent(span).into(),
        })
    }
    fn glob_filter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Filter> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
        let ((negated, left, right), span) = (
            combinator::opt((self.readers.tokens.keyword(Keyword::Not), multispace1))
                .map(|not| not.is_some()),
            combinator::preceded(
                (
                    self.readers.tokens.keyword(Keyword::GlobAny),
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
            span: SourceExtent(span).into(),
        })
    }
    fn comparison_filter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Filter> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.readers.tokens.operand(cursor);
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
            span: SourceExtent(span).into(),
        })
    }
    fn test<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenTest> {
        combinator::alt((
            self.readers
                .tokens
                .mark(Mark::Different)
                .value(WrittenTest::NotEqual),
            self.readers
                .tokens
                .mark(Mark::AtMost)
                .value(WrittenTest::LessThanOrEqual),
            self.readers
                .tokens
                .mark(Mark::AtLeast)
                .value(WrittenTest::GreaterThanOrEqual),
            '='.value(WrittenTest::Equal),
            '<'.value(WrittenTest::LessThan),
            '>'.value(WrittenTest::GreaterThan),
            (
                self.readers.tokens.keyword(Keyword::Not),
                multispace1,
                self.readers.tokens.keyword(Keyword::In),
            )
                .value(WrittenTest::NotIn),
            self.readers
                .tokens
                .keyword(Keyword::In)
                .value(WrittenTest::In),
        ))
        .parse_next(input)
    }
}
/// Type family used by all productions in a grammar.
pub trait QuerySyntaxEnv: Send + Sync {
    /// Current input position.
    type Cursor<'i>;
    /// Recoverable or committed failure.
    type Fault;
}

impl QuerySyntaxEnv for QueryGrammar {
    type Cursor<'i> = LocatingSlice<&'i str>;
    type Fault = ErrMode<ContextError>;
}
