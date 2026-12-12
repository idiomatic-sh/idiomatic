//! Read arguments, operands, calls, literals and punctuation.
use crate::query_syntax::types::{
    Argument, ArgumentValue, Call, ColumnReference, WrittenApplied, WrittenFunction, WrittenOperand,
};
use crate::query_tokens::types::{QuerySpan, WrittenLiteral, WrittenParameter};
use crate::syntax::constants::{Keyword, Mark, keyword_text, mark_text};
use instrumentation::Instruments;

use ryo_operators::{AliasName, SourceAlias};
use ryo_relations::Integer;
use ryo_table::ColumnName;
use winnow::ascii::{digit1, multispace0};
use winnow::combinator::{alt, delimited, opt, preceded, separated, terminated};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
use winnow::token::take_till;
/// Borrowed source word recognised by the lexer.
pub(crate) struct BareWord<'i>(pub &'i str);

/// One side of a comparison: a parameter, a text, a number, a function's call or a column.
pub(crate) fn operand(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenOperand> {
    alt((
        parameter.map(WrittenOperand::Parameter),
        string.map(WrittenOperand::Text),
        number.map(WrittenOperand::Number),
        function.map(WrittenOperand::Function),
        column_reference.map(WrittenOperand::Column),
    ))
    .parse_next(input)
}

/// `concat(a, b)`, `pascal(pkg)`: a function applied to operands.
pub(crate) fn function(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenApplied> {
    let ((function, arguments), span) = (
        terminated(
            alt((
                keyword(Keyword::Concat).value(WrittenFunction::Concat),
                keyword(Keyword::Pascal).value(WrittenFunction::Pascal),
                keyword(Keyword::Camel).value(WrittenFunction::Camel),
                keyword(Keyword::Snake).value(WrittenFunction::Snake),
                keyword(Keyword::Kebab).value(WrittenFunction::Kebab),
                keyword(Keyword::Lower).value(WrittenFunction::Lower),
            )),
            (multispace0, '(', multispace0),
        ),
        terminated(
            separated(1.., operand, (multispace0, ',', multispace0)),
            (multispace0, ')'),
        ),
    )
        .with_span()
        .parse_next(input)?;
    Ok(WrittenApplied {
        function,
        arguments,
        span: token_span(span),
    })
}

/// `alias.column`, or `column`; a column is a word or a string.
pub(crate) fn column_reference(input: &mut LocatingSlice<&'_ str>) -> ModalResult<ColumnReference> {
    let can_qualify = !input.starts_with('"');
    let name = name_or_string(input)?;
    if can_qualify
        && input.starts_with('.')
        && let Some(column) = opt(preceded('.', name_or_string)).parse_next(input)?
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

/// Parse a named call and its ordered arguments.
pub(crate) struct CallReader<'i, I> {
    /// Instruments supplied by the syntax reader.
    instruments: &'i I,
}
impl<'i, I: Instruments> CallReader<'i, I> {
    /// Borrow the syntax reader's instruments for this document.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// `name(argument=value, ...)`.
    pub(crate) fn call(&self, input: &mut LocatingSlice<&'_ str>) -> ModalResult<Call> {
        let point = concat!(module_path!(), stringify!(::call)).into();
        self.instruments.measure(point, || {
            let ((name, arguments), span) = (
                terminated(word, (multispace0, '(', multispace0)),
                terminated(
                    separated(0.., argument, (multispace0, ',', multispace0)),
                    (multispace0, opt((',', multispace0)), ')'),
                ),
            )
                .with_span()
                .parse_next(input)?;
            Ok(Call {
                name: crate::program::service::owned::<crate::syntax::types::OperationName>(
                    Box::from(name.0),
                ),
                arguments,
                span: token_span(span),
            })
        })
    }
}

/// One named argument of a call, `name = value` or `name: value`.
pub(crate) fn argument(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Argument> {
    let (name, value) = (
        terminated(name_or_string, (multispace0, alt(('=', ':')), multispace0)),
        value,
    )
        .parse_next(input)?;
    Ok(Argument {
        name: crate::program::service::owned::<crate::syntax::types::ArgumentName>(Box::from(
            name.0,
        )),
        value,
    })
}

/// The value of an argument: a text, a number, a parameter, a list, a map or a word.
pub(crate) fn value(input: &mut LocatingSlice<&'_ str>) -> ModalResult<ArgumentValue> {
    alt((
        string.map(ArgumentValue::Text),
        number.map(ArgumentValue::Number),
        parameter.map(ArgumentValue::Parameter),
        delimited(
            ('[', multispace0),
            separated(0.., value, (multispace0, ',', multispace0)),
            (multispace0, ']'),
        )
        .map(ArgumentValue::List),
        delimited(
            ('{', multispace0),
            separated(0.., argument, (multispace0, ',', multispace0)),
            (multispace0, '}'),
        )
        .map(ArgumentValue::Map),
        word.map(|word| {
            ArgumentValue::Word(crate::program::service::owned::<
                crate::syntax::types::WordText,
            >(Box::from(word.0)))
        }),
    ))
    .parse_next(input)
}

/// `$name`.
pub(crate) fn parameter(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenParameter> {
    preceded('$', word)
        .map(|name| crate::program::service::owned::<WrittenParameter>(Box::from(name.0)))
        .parse_next(input)
}

/// A whole number.
pub(crate) fn number(input: &mut LocatingSlice<&'_ str>) -> ModalResult<Integer> {
    digit1
        .try_map(str::parse::<i64>)
        .map(Integer::from)
        .parse_next(input)
}

/// A word, or a string in quotes: how a column or a key is written.
pub(crate) fn name_or_string<'i>(input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    alt((quoted, word)).parse_next(input)
}

/// Borrow a quoted spelling until its owning AST field is known.
pub(crate) fn quoted<'i>(input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    delimited('"', take_till(0.., '"'), '"')
        .map(BareWord)
        .parse_next(input)
}

/// Store a text literal in the returned AST.
pub(crate) fn string(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenLiteral> {
    quoted
        .map(|value| crate::program::service::owned::<WrittenLiteral>(Box::from(value.0)))
        .parse_next(input)
}

/// Letters, digits, `_` and `-`: `trait-files`, `max-lines`, `emit`.
pub(crate) fn word<'i>(input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
    let bytes = input.as_bytes();
    let end = bytes
        .iter()
        .position(|&byte| !WORD_BYTES.contains_token(byte))
        .unwrap_or(bytes.len());
    if end == 0 {
        return winnow::combinator::fail.parse_next(input);
    }
    Ok(BareWord(input.next_slice(end)))
}

/// Winnow's byte predicate for an unquoted RyoQL name.
const WORD_BYTES: (
    std::ops::RangeInclusive<u8>,
    std::ops::RangeInclusive<u8>,
    std::ops::RangeInclusive<u8>,
    u8,
    u8,
) = (b'a'..=b'z', b'A'..=b'Z', b'0'..=b'9', b'_', b'-');

/// Compare only the expected spelling when alternatives try a keyword. A longer word
/// with this prefix belongs to the next alternative, and must leave the stream untouched.
pub(crate) fn keyword<'i>(
    expected: Keyword,
) -> impl Parser<LocatingSlice<&'i str>, BareWord<'i>, winnow::error::ErrMode<winnow::error::ContextError>>
{
    let word = keyword_text(expected);
    move |input: &mut LocatingSlice<&'i str>| {
        if input.starts_with(word)
            && !input
                .as_bytes()
                .get(word.len())
                .is_some_and(|&byte| WORD_BYTES.contains_token(byte))
        {
            Ok(BareWord(input.next_slice(word.len())))
        } else {
            winnow::combinator::fail.parse_next(input)
        }
    }
}

/// A mark of more than one character.
pub(crate) fn mark<'i>(
    expected: Mark,
) -> impl Parser<LocatingSlice<&'i str>, BareWord<'i>, winnow::error::ErrMode<winnow::error::ContextError>>
{
    mark_text(expected).map(BareWord)
}

/// Byte interval reported by the Winnow source cursor.
type SourceExtent = std::ops::Range<usize>;

/// Preserve both UTF-8 byte offsets obtained from Winnow's located source.
pub(crate) fn token_span(range: SourceExtent) -> QuerySpan {
    QuerySpan {
        start: range.start.into(),
        end: range.end.into(),
    }
}
