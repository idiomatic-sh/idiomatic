//! Read arguments, operands, calls, literals and punctuation.
use super::interface::ArgumentGrammar;
use super::interface::QueryTokens;
use super::types::BareWord;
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
use winnow::error::{ContextError, ErrMode};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
use winnow::token::take_till;

/// Winnow's byte predicate for an unquoted RyoQL name.
const WORD_BYTES: (
    std::ops::RangeInclusive<u8>,
    std::ops::RangeInclusive<u8>,
    std::ops::RangeInclusive<u8>,
    u8,
    u8,
) = (b'a'..=b'z', b'A'..=b'Z', b'0'..=b'9', b'_', b'-');

/// Byte interval reported by the Winnow source cursor.
type SourceExtent = std::ops::Range<usize>;

/// Preserve both UTF-8 byte offsets obtained from Winnow's located source.
impl From<SourceExtent> for QuerySpan {
    fn from(range: SourceExtent) -> Self {
        QuerySpan {
            start: range.start.into(),
            end: range.end.into(),
        }
    }
}

/// Read operations, literals, operands and names.
#[derive(Debug)]
pub struct QueryTokensService<I> {
    /// Root-selected instrumentation.
    instruments: I,
}
impl<I: Instruments> QueryTokensService<I> {
    /// Record operation calls with the selected instruments.
    #[must_use = "use this reader for syntax operations"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<'i, I: Instruments> QueryTokens<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>
    for QueryTokensService<I>
{
    fn operand(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenOperand> {
        let parse_parameter = |cursor: &mut LocatingSlice<_>| self.parameter(cursor);
        let parse_string = |cursor: &mut LocatingSlice<_>| self.string(cursor);
        let parse_number = |cursor: &mut LocatingSlice<_>| self.number(cursor);
        let parse_function = |cursor: &mut LocatingSlice<_>| self.function(cursor);
        let parse_column_reference = |cursor: &mut LocatingSlice<_>| self.column_reference(cursor);
        alt((
            parse_parameter.map(WrittenOperand::Parameter),
            parse_string.map(WrittenOperand::Text),
            parse_number.map(WrittenOperand::Number),
            parse_function.map(WrittenOperand::Function),
            parse_column_reference.map(WrittenOperand::Column),
        ))
        .parse_next(input)
    }
    fn function(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenApplied> {
        let parse_operand = |cursor: &mut LocatingSlice<_>| self.operand(cursor);
        let ((function, arguments), span) = (
            terminated(
                alt((
                    self.keyword(Keyword::Concat).value(WrittenFunction::Concat),
                    self.keyword(Keyword::Pascal).value(WrittenFunction::Pascal),
                    self.keyword(Keyword::Camel).value(WrittenFunction::Camel),
                    self.keyword(Keyword::Snake).value(WrittenFunction::Snake),
                    self.keyword(Keyword::Kebab).value(WrittenFunction::Kebab),
                    self.keyword(Keyword::Lower).value(WrittenFunction::Lower),
                )),
                (multispace0, '(', multispace0),
            ),
            terminated(
                separated(1.., parse_operand, (multispace0, ',', multispace0)),
                (multispace0, ')'),
            ),
        )
            .with_span()
            .parse_next(input)?;
        Ok(WrittenApplied {
            function,
            arguments,
            span: QuerySpan::from(span),
        })
    }
    fn column_reference(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ColumnReference> {
        let parse_name_or_string = |cursor: &mut LocatingSlice<_>| self.name_or_string(cursor);
        let can_qualify = !input.starts_with('"');
        let name = self.name_or_string(input)?;
        if can_qualify
            && input.starts_with('.')
            && let Some(column) = opt(preceded('.', parse_name_or_string)).parse_next(input)?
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
    fn call(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Call> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        let parse_argument = |cursor: &mut LocatingSlice<_>| self.argument(cursor);
        let point = concat!(module_path!(), stringify!(::call)).into();
        self.instruments.measure(point, || {
            let ((name, arguments), span) = (
                terminated(parse_word, (multispace0, '(', multispace0)),
                terminated(
                    separated(0.., parse_argument, (multispace0, ',', multispace0)),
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
                span: QuerySpan::from(span),
            })
        })
    }
    fn number(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Integer> {
        digit1
            .try_map(str::parse::<i64>)
            .map(Integer::from)
            .parse_next(input)
    }
    fn name_or_string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        let parse_quoted = |cursor: &mut LocatingSlice<_>| self.quoted(cursor);
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        alt((parse_quoted, parse_word)).parse_next(input)
    }
    fn quoted(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        delimited('"', take_till(0.., '"'), '"')
            .map(BareWord)
            .parse_next(input)
    }
    fn string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenLiteral> {
        let parse_quoted = |cursor: &mut LocatingSlice<_>| self.quoted(cursor);
        parse_quoted
            .map(|value| crate::program::service::owned::<WrittenLiteral>(Box::from(value.0)))
            .parse_next(input)
    }
    fn word(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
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
    fn keyword(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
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
    fn mark(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        move |input| mark_text(expected).map(BareWord).parse_next(input)
    }
}
impl<'i, I: Instruments> ArgumentGrammar<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>
    for QueryTokensService<I>
{
    fn argument(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Argument> {
        let parse_name_or_string = |cursor: &mut LocatingSlice<_>| self.name_or_string(cursor);
        let parse_value = |cursor: &mut LocatingSlice<_>| self.value(cursor);
        let (name, value) = (
            terminated(
                parse_name_or_string,
                (multispace0, alt(('=', ':')), multispace0),
            ),
            parse_value,
        )
            .parse_next(input)?;
        Ok(Argument {
            name: crate::program::service::owned::<crate::syntax::types::ArgumentName>(Box::from(
                name.0,
            )),
            value,
        })
    }
    fn value(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ArgumentValue> {
        let parse_string = |cursor: &mut LocatingSlice<_>| self.string(cursor);
        let parse_number = |cursor: &mut LocatingSlice<_>| self.number(cursor);
        let parse_parameter = |cursor: &mut LocatingSlice<_>| self.parameter(cursor);
        let parse_value = |cursor: &mut LocatingSlice<_>| self.value(cursor);
        let parse_argument = |cursor: &mut LocatingSlice<_>| self.argument(cursor);
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        alt((
            parse_string.map(ArgumentValue::Text),
            parse_number.map(ArgumentValue::Number),
            parse_parameter.map(ArgumentValue::Parameter),
            delimited(
                ('[', multispace0),
                separated(0.., parse_value, (multispace0, ',', multispace0)),
                (multispace0, ']'),
            )
            .map(ArgumentValue::List),
            delimited(
                ('{', multispace0),
                separated(0.., parse_argument, (multispace0, ',', multispace0)),
                (multispace0, '}'),
            )
            .map(ArgumentValue::Map),
            parse_word.map(|word| {
                ArgumentValue::Word(crate::program::service::owned::<
                    crate::syntax::types::WordText,
                >(Box::from(word.0)))
            }),
        ))
        .parse_next(input)
    }
    fn parameter(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenParameter> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        preceded('$', parse_word)
            .map(|name| crate::program::service::owned::<WrittenParameter>(Box::from(name.0)))
            .parse_next(input)
    }
}
