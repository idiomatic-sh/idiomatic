//! Read arguments, operands, calls, literals and punctuation.
use super::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault};

use crate::query_syntax::types::Argument;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::ColumnReference;
use crate::query_syntax::types::WrittenApplied;
use crate::query_syntax::types::WrittenFunction;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::ArgumentName;
use crate::query_tokens::types::BareWord;
use crate::query_tokens::types::Keyword;
use crate::query_tokens::types::Mark;
use crate::query_tokens::types::OperationName;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::WordText;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenParameter;
use crate::query_tokens::types::{ParsedSpan, SourceExtent};
use crate::ryo_ql_syntax::constants as ryo_ql_syntax_constants;
use instrumentation::Instruments;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::SourceAlias;
use ryo_relations::cells::types::Integer;
use ryo_table::table::types::ColumnName;
use std::ops::RangeInclusive;
use winnow::ascii::digit1;
use winnow::ascii::multispace0;
use winnow::combinator;
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
use winnow::token;

/// Winnow's byte predicate for an unquoted RyoQL name.
const WORD_BYTES: (
    RangeInclusive<u8>,
    RangeInclusive<u8>,
    RangeInclusive<u8>,
    u8,
    u8,
) = (b'a'..=b'z', b'A'..=b'Z', b'0'..=b'9', b'_', b'-');

/// Preserve both UTF-8 byte offsets obtained from Winnow's located source.
impl From<SourceExtent> for ParsedSpan {
    fn from(SourceExtent(range): SourceExtent) -> Self {
        Self(QuerySpan {
            start: range.start.into(),
            end: range.end.into(),
        })
    }
}

/// Read operations, literals, operands and names.
#[derive(Debug)]
pub(super) struct QueryTokensService<I> {
    /// Root-selected instrumentation.
    instruments: I,
}
impl<'i, I: Instruments> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>
    for QueryTokensService<I>
{
    fn operand(&self, input: &mut QueryCursor<'i>) -> Result<WrittenOperand, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = operand(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn function(&self, input: &mut QueryCursor<'i>) -> Result<WrittenApplied, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = function(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn column_reference(
        &self,
        input: &mut QueryCursor<'i>,
    ) -> Result<ColumnReference, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = column_reference(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn call(&self, input: &mut QueryCursor<'i>) -> Result<Call, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.parse_call(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn number(&self, input: &mut QueryCursor<'i>) -> Result<Integer, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = number(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn name_or_string(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = name_or_string(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn quoted(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = quoted(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn string(&self, input: &mut QueryCursor<'i>) -> Result<WrittenLiteral, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = string(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn word(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = word(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn keyword(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut parser = keyword(expected);
        move |input| {
            let mut stream = ryo_ql_syntax_constants::stream(*input)?;
            let result = parser(&mut stream);
            ryo_ql_syntax_constants::finish(input, stream, result)
        }
    }
    fn mark(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut parser = mark(expected);
        move |input| {
            let mut stream = ryo_ql_syntax_constants::stream(*input)?;
            let result = parser(&mut stream);
            ryo_ql_syntax_constants::finish(input, stream, result)
        }
    }
}
impl<I: Instruments> QueryTokensService<I> {
    /// Record operation calls with the selected instruments.
    #[must_use = "use this reader for syntax operations"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// `name(argument=value, ...)`.
    fn parse_call(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Call> {
        let point = concat!(module_path!(), stringify!(::call)).into();
        self.instruments.measure(point, || {
            let ((name, arguments), span) = (
                combinator::terminated(word, (multispace0, '(', multispace0)),
                combinator::terminated(
                    combinator::separated(0.., argument, (multispace0, ',', multispace0)),
                    (multispace0, combinator::opt((',', multispace0)), ')'),
                ),
            )
                .with_span()
                .parse_next(input)?;
            Ok(Call {
                name: OperationName(Box::from(name.0)),
                arguments,
                span: ParsedSpan::from(SourceExtent(span)).0,
            })
        })
    }
}
/// One side of a comparison: a parameter, a text, a number, a function's call or a column.
fn operand(input: &mut LocatingSlice<&str>) -> ModalResult<WrittenOperand> {
    combinator::alt((
        parameter.map(WrittenOperand::Parameter),
        string.map(WrittenOperand::Text),
        number.map(WrittenOperand::Number),
        function.map(WrittenOperand::Function),
        column_reference.map(WrittenOperand::Column),
    ))
    .parse_next(input)
}
/// `concat(a, b)`, `pascal(pkg)`: a function applied to operands.
fn function(input: &mut LocatingSlice<&str>) -> ModalResult<WrittenApplied> {
    let ((function, arguments), span) = (
        combinator::terminated(
            combinator::alt((
                keyword(Keyword::Concat).value(WrittenFunction::Concat),
                keyword(Keyword::Pascal).value(WrittenFunction::Pascal),
                keyword(Keyword::Camel).value(WrittenFunction::Camel),
                keyword(Keyword::Snake).value(WrittenFunction::Snake),
                keyword(Keyword::Kebab).value(WrittenFunction::Kebab),
                keyword(Keyword::Lower).value(WrittenFunction::Lower),
            )),
            (multispace0, '(', multispace0),
        ),
        combinator::terminated(
            combinator::separated(1.., operand, (multispace0, ',', multispace0)),
            (multispace0, ')'),
        ),
    )
        .with_span()
        .parse_next(input)?;
    Ok(WrittenApplied {
        function,
        arguments,
        span: ParsedSpan::from(SourceExtent(span)).0,
    })
}
/// `alias.column`, or `column`; a column is a word or a string.
fn column_reference(input: &mut LocatingSlice<&str>) -> ModalResult<ColumnReference> {
    let can_qualify = !input.starts_with('"');
    let name = name_or_string(input)?;
    if can_qualify
        && input.starts_with('.')
        && let Some(column) =
            combinator::opt(combinator::preceded('.', name_or_string)).parse_next(input)?
    {
        return Ok(ColumnReference {
            alias: SourceAlias::Written(AliasName::from(name.0.to_owned())),
            column: ColumnName::from(column.0.to_owned()),
        });
    }
    Ok(ColumnReference {
        alias: SourceAlias::Unwritten,
        column: ColumnName::from(name.0.to_owned()),
    })
}
/// A whole number.
fn number(input: &mut LocatingSlice<&str>) -> ModalResult<Integer> {
    digit1
        .try_map(str::parse::<i64>)
        .map(Integer::from)
        .parse_next(input)
}
/// A word, or a string in quotes: how a column or a key is written.
fn name_or_string<'i>(input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    combinator::alt((quoted, word)).parse_next(input)
}
/// Borrow a quoted spelling until its owning AST field is known.
fn quoted<'i>(input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    combinator::delimited('"', token::take_till(0.., '"'), '"')
        .map(BareWord)
        .parse_next(input)
}
/// Store a text literal in the returned AST.
fn string(input: &mut LocatingSlice<&str>) -> ModalResult<WrittenLiteral> {
    quoted
        .map(|value| WrittenLiteral(Box::from(value.0)))
        .parse_next(input)
}
/// Letters, digits, `_` and `-`: `trait-files`, `max-lines`, `emit`.
fn word<'i>(input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    let bytes = input.as_bytes();
    let end = bytes
        .iter()
        .position(|&byte| !WORD_BYTES.contains_token(byte))
        .unwrap_or(bytes.len());
    if end == 0 {
        return combinator::fail.parse_next(input);
    }
    Ok(BareWord(input.next_slice(end)))
}
/// Compare only the expected spelling when alternatives try a keyword. A longer word with this prefix belongs to the next alternative, and must leave the stream untouched.
fn keyword<'i>(
    expected: Keyword,
) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    let word = ryo_ql_syntax_constants::keyword_text(expected);
    move |input: &mut LocatingSlice<&'i str>| {
        if input.starts_with(word)
            && !input
                .as_bytes()
                .get(word.len())
                .is_some_and(|&byte| WORD_BYTES.contains_token(byte))
        {
            Ok(BareWord(input.next_slice(word.len())))
        } else {
            combinator::fail.parse_next(input)
        }
    }
}
/// A mark of more than one character.
fn mark<'i>(
    expected: Mark,
) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    move |input| {
        ryo_ql_syntax_constants::mark_text(expected)
            .map(BareWord)
            .parse_next(input)
    }
}
/// One named argument of a call, `name = value` or `name: value`.
fn argument(input: &mut LocatingSlice<&str>) -> ModalResult<Argument> {
    let (name, value) = (
        combinator::terminated(
            name_or_string,
            (multispace0, combinator::alt(('=', ':')), multispace0),
        ),
        value,
    )
        .parse_next(input)?;
    Ok(Argument {
        name: ArgumentName(Box::from(name.0)),
        value,
    })
}
/// The value of an argument: a text, a number, a parameter, a list, a map or a word.
fn value(input: &mut LocatingSlice<&str>) -> ModalResult<ArgumentValue> {
    combinator::alt((
        string.map(ArgumentValue::Text),
        number.map(ArgumentValue::Number),
        parameter.map(ArgumentValue::Parameter),
        combinator::delimited(
            ('[', multispace0),
            combinator::separated(0.., value, (multispace0, ',', multispace0)),
            (multispace0, ']'),
        )
        .map(ArgumentValue::List),
        combinator::delimited(
            ('{', multispace0),
            combinator::separated(0.., argument, (multispace0, ',', multispace0)),
            (multispace0, '}'),
        )
        .map(ArgumentValue::Map),
        word.map(|word| ArgumentValue::Word(WordText(Box::from(word.0)))),
    ))
    .parse_next(input)
}
/// `$name`.
fn parameter(input: &mut LocatingSlice<&str>) -> ModalResult<WrittenParameter> {
    combinator::preceded('$', word)
        .map(|name| WrittenParameter(Box::from(name.0)))
        .parse_next(input)
}

impl<'i> From<&'i str> for QueryCursor<'i> {
    fn from(original: &'i str) -> Self {
        Self {
            original: original.into(),
            position: 0.into(),
        }
    }
}
impl<'i> From<QueryCursor<'i>> for &'i str {
    fn from(cursor: QueryCursor<'i>) -> Self {
        <&str>::from(cursor.original)
            .get(usize::from(cursor.position)..)
            .unwrap_or_default()
    }
}

impl From<QueryCursor<'_>> for ByteOffset {
    fn from(cursor: QueryCursor<'_>) -> Self {
        cursor.position
    }
}
