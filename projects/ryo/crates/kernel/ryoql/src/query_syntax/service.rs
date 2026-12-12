//! Read queries, projections, joins and filter expressions.
use crate::program::service::owned;
use crate::query_syntax::types::{
    Columns, Condition, Expression, Filter, Join, JoinKey, Joining, QuerySource, Renaming, Select,
    SelectColumn, SelectedValue, SourceReference, WrittenOperand, WrittenTest,
};
use crate::query_tokens::service::token_span;
use crate::query_tokens::service::{
    CallReader, column_reference, function, keyword, mark, name_or_string, number, operand, quoted,
    string, word,
};
use crate::query_tokens::types::{StepIdentified, StepName};
use crate::syntax::constants::{Keyword, Mark};
use instrumentation::Instruments;
use winnow::stream::LocatingSlice;

use ryo_operators::{AliasName, SourceAlias};
use ryo_table::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::combinator::{alt, cut_err, delimited, opt, preceded, separated, terminated};
use winnow::prelude::*;
/// Read the right-hand side of a step.
pub(crate) struct ExpressionReader<'i, I> {
    /// Instruments supplied by the syntax reader.
    instruments: &'i I,
}
impl<'i, I: Instruments> ExpressionReader<'i, I> {
    /// Borrow the syntax reader's instruments for this document.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// The right side of a `let`: a `select` statement or an operation's call.
    pub(crate) fn expression(&self, input: &mut LocatingSlice<&'_ str>) -> ModalResult<Expression> {
        let point = concat!(module_path!(), stringify!(::expression)).into();
        self.instruments.measure(point, || {
            alt((
                select.map(Expression::Select),
                (|cursor: &mut LocatingSlice<&str>| CallReader::new(self.instruments).call(cursor))
                    .map(Expression::Call),
            ))
            .parse_next(input)
        })
    }
}

/// `select columns from source join source on a = b where filters`.
pub(crate) fn select(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Select> {
    (keyword(Keyword::Select), multispace1)
        .void()
        .parse_next(input)?;
    let columns = alt((
        '*'.map(|_| Columns::Every),
        separated(1.., select_column, (multispace0, ',', multispace0)).map(Columns::Listed),
    ))
    .parse_next(input)?;
    (multispace1, keyword(Keyword::From), multispace1)
        .void()
        .parse_next(input)?;
    let from = source.parse_next(input)?;
    let join = opt(join)
        .parse_next(input)?
        .map_or(Joining::Alone, Joining::Joined);
    let filters = filters.parse_next(input)?;
    Ok(Select {
        columns,
        from,
        join,
        filters,
    })
}

/// One column a `select` lists (a column, or a function applied to columns and texts), with the name it is renamed to
/// when it has one.
pub(crate) fn select_column(input: &mut LocatingSlice<&'_ str>) -> ModalResult<SelectColumn> {
    let column = alt((
        function.map(SelectedValue::Applied),
        number.map(|value| SelectedValue::Constant(WrittenOperand::Number(value))),
        column_reference.map(SelectedValue::Column),
    ))
    .parse_next(input)?;
    let rename = opt(preceded(
        (multispace1, keyword(Keyword::As), multispace1),
        name_or_string.map(|name| ColumnName::from(String::from(name.0))),
    ))
    .parse_next(input)?
    .map_or(Renaming::Unchanged, Renaming::Renamed);
    Ok(SelectColumn { column, rename })
}

/// `"relation"` or `step`, then an optional `as alias`.
pub(crate) fn source(input: &mut LocatingSlice<&'_ str>) -> ModalResult<QuerySource> {
    let ((reference, alias), span) = (
        alt((
            quoted.map(|name| {
                SourceReference::Relation(owned::<crate::syntax::types::WrittenRelation>(
                    Box::from(name.0),
                ))
            }),
            word.map(|name| {
                SourceReference::Step(StepName(
                    owned::<crate::syntax::types::StepSpelling>(name.0.into()),
                    StepIdentified::Unassigned,
                ))
            }),
        )),
        opt(preceded(
            (multispace1, keyword(Keyword::As), multispace1),
            word,
        )),
    )
        .with_span()
        .parse_next(input)?;
    Ok(QuerySource {
        reference,
        alias: alias.map_or(SourceAlias::Unwritten, |alias| {
            SourceAlias::Written(AliasName::from(alias.0.to_owned()))
        }),
        span: token_span(span),
    })
}

/// ` join source on a = b and c = d`.
pub(crate) fn join(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Join> {
    (multispace1, keyword(Keyword::Join), multispace1)
        .void()
        .parse_next(input)?;
    let source = source.parse_next(input)?;
    (multispace1, keyword(Keyword::On), multispace1)
        .void()
        .parse_next(input)?;
    let on = separated(
        1..,
        join_key,
        (multispace1, keyword(Keyword::And), multispace1),
    )
    .parse_next(input)?;
    Ok(Join { source, on })
}

/// `a = b`.
pub(crate) fn join_key(input: &mut LocatingSlice<&'_ str>) -> ModalResult<JoinKey> {
    let left = column_reference.parse_next(input)?;
    (multispace0, '=', multispace0).void().parse_next(input)?;
    let right = column_reference.parse_next(input)?;
    Ok(JoinKey { left, right })
}

/// An omitted `where` imposes no constraints. A written `where` requires a condition.
pub(crate) fn filters(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Vec<Condition>> {
    if opt((multispace1, keyword(Keyword::Where)))
        .parse_next(input)?
        .is_none()
    {
        return Ok(Vec::new());
    }
    cut_err(preceded(multispace1, condition))
        .map(conditions_of)
        .parse_next(input)
}

/// `a or b and c`: the alternatives `or` separates, each a conjunction, so `and` binds tighter than `or`.
pub(crate) fn condition(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Vec<Vec<Condition>>> {
    separated(
        1..,
        conjunction,
        (multispace1, keyword(Keyword::Or), multispace1),
    )
    .parse_next(input)
}

/// `a and b`: conditions that all hold; a group in parentheses with no `or` is read as its conditions.
pub(crate) fn conjunction(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Vec<Condition>> {
    let factors: Vec<Vec<Condition>> = separated(
        1..,
        factor,
        (multispace1, keyword(Keyword::And), multispace1),
    )
    .parse_next(input)?;
    Ok(factors.into_iter().flatten().collect())
}

/// `not` a factor, `(a or b)`, a condition in parentheses, a membership in a written list, or one filter.
pub(crate) fn factor(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Vec<Condition>> {
    alt((
        delimited(('(', multispace0), condition, (multispace0, ')')).map(conditions_of),
        written_membership,
        filter.map(|test| vec![Condition::Test(test)]),
        // The named negative glob test is a filter in its own right.
        preceded((keyword(Keyword::Not), multispace1), factor)
            .map(|negated| vec![Condition::Not(negated)]),
    ))
    .parse_next(input)
}

/// `left in ["a", "b"]` and `left not in ["a", "b"]`: membership in a list the query writes, where a list parameter is
/// accepted. It is read as the comparisons that say it: `in` as one alternative for each written value, as `left = "a" or
/// left = "b"` is, and `not in` as a `!=` for each. A list has one value at least.
pub(crate) fn written_membership(
    input: &mut LocatingSlice<&'_ str>,
) -> ModalResult<Vec<Condition>> {
    let ((left, test, values), span) = (
        terminated(operand, multispace1),
        alt((
            (keyword(Keyword::Not), multispace1, keyword(Keyword::In)).value(WrittenTest::NotEqual),
            keyword(Keyword::In).value(WrittenTest::Equal),
        )),
        preceded(
            (multispace0, '[', multispace0),
            cut_err(terminated(
                separated(
                    1..,
                    alt((
                        string.map(WrittenOperand::Text),
                        number.map(WrittenOperand::Number),
                    )),
                    (multispace0, ',', multispace0),
                ),
                (multispace0, opt((',', multispace0)), ']'),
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
            span: token_span(span.clone()),
        })
    });
    Ok(if test == WrittenTest::Equal {
        conditions_of(tests.map(|condition| vec![condition]).collect())
    } else {
        tests.collect()
    })
}

/// The conditions the alternatives of an `or` make: those of the one alternative, or one condition that any of them holds.
fn conditions_of(mut alternatives: Vec<Vec<Condition>>) -> Vec<Condition> {
    if alternatives.len() == 1 {
        alternatives.pop().unwrap_or_default()
    } else {
        vec![Condition::Any(alternatives)]
    }
}

/// One condition of a `where`: a glob, a comparison of texts or numbers, or a test of two operands.
pub(crate) fn filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    alt((
        glob_filter,
        float_text_filter,
        numeric_filter,
        integer_successor_filter,
        affix_filter,
        comparison_filter,
    ))
    .parse_next(input)
}

/// `starts_with(text, prefix)` and `ends_with(text, suffix)`.
pub(crate) fn affix_filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    let ((test, left, right), span) = (
        terminated(
            alt((
                keyword(Keyword::NaturalLt).value(WrittenTest::NaturalLessThan),
                keyword(Keyword::StartsWith).value(WrittenTest::StartsWith),
                keyword(Keyword::Matches).value(WrittenTest::Matches),
                keyword(Keyword::EndsWith).value(WrittenTest::EndsWith),
            )),
            (multispace0, '(', multispace0),
        ),
        terminated(operand, (multispace0, ',', multispace0)),
        terminated(operand, (multispace0, ')')),
    )
        .with_span()
        .parse_next(input)?;
    Ok(Filter {
        left,
        test,
        right,
        span: token_span(span),
    })
}

/// `float_text_gte(left, right)`.
pub(crate) fn float_text_filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    let ((left, right), span) = (
        preceded(
            (
                keyword(Keyword::FloatTextGte),
                multispace0,
                '(',
                multispace0,
            ),
            terminated(operand, (multispace0, ',', multispace0)),
        ),
        terminated(operand, (multispace0, ')')),
    )
        .with_span()
        .parse_next(input)?;
    Ok(Filter {
        left,
        test: WrittenTest::FloatTextGreaterThanOrEqual,
        right,
        span: token_span(span),
    })
}

/// `numeric_gte(left, right)`.
pub(crate) fn numeric_filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    let ((left, right), span) = (
        preceded(
            (keyword(Keyword::NumericGte), multispace0, '(', multispace0),
            terminated(operand, (multispace0, ',', multispace0)),
        ),
        terminated(operand, (multispace0, ')')),
    )
        .with_span()
        .parse_next(input)?;
    Ok(Filter {
        left,
        test: WrittenTest::NumericGreaterThanOrEqual,
        right,
        span: token_span(span),
    })
}

/// `integer_successor(left, right)`.
pub(crate) fn integer_successor_filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    let ((left, right), span) = (
        preceded(
            (
                keyword(Keyword::IntegerSuccessor),
                multispace0,
                '(',
                multispace0,
            ),
            terminated(operand, (multispace0, ',', multispace0)),
        ),
        terminated(operand, (multispace0, ')')),
    )
        .with_span()
        .parse_next(input)?;
    Ok(Filter {
        left,
        test: WrittenTest::IntegerSuccessor,
        right,
        span: token_span(span),
    })
}

/// `glob_any(left, right)` and `not glob_any(left, right)`.
pub(crate) fn glob_filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    let ((negated, left, right), span) = (
        opt((keyword(Keyword::Not), multispace1)).map(|not| not.is_some()),
        preceded(
            (keyword(Keyword::GlobAny), multispace0, '(', multispace0),
            terminated(operand, (multispace0, ',', multispace0)),
        ),
        terminated(operand, (multispace0, ')')),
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
        span: token_span(span),
    })
}

/// `left = right`, `left in right`, and the rest of the comparisons.
pub(crate) fn comparison_filter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Filter> {
    let ((left, test, right), span) = (
        terminated(operand, multispace0),
        terminated(test, multispace0),
        // Once a test is read, only its right side can follow: a failure here is reported where the side begins, not at the start of
        // the statement.
        cut_err(operand),
    )
        .with_span()
        .parse_next(input)?;
    Ok(Filter {
        left,
        test,
        right,
        span: token_span(span),
    })
}

/// The test a comparison makes, by its mark: `!=`, `<=`, `>=`, `=`, `<` or `>`.
pub(crate) fn test(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenTest> {
    alt((
        mark(Mark::Different).value(WrittenTest::NotEqual),
        mark(Mark::AtMost).value(WrittenTest::LessThanOrEqual),
        mark(Mark::AtLeast).value(WrittenTest::GreaterThanOrEqual),
        '='.value(WrittenTest::Equal),
        '<'.value(WrittenTest::LessThan),
        '>'.value(WrittenTest::GreaterThan),
        (keyword(Keyword::Not), multispace1, keyword(Keyword::In)).value(WrittenTest::NotIn),
        keyword(Keyword::In).value(WrittenTest::In),
    ))
    .parse_next(input)
}
