//! Read arguments, operands, calls, literals and punctuation.
use super::interface::QueryTokensServicePort;
use crate::query_tokens::types::QueryGrammar;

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
use crate::query_tokens::types::SourceExtent;
use crate::query_tokens::types::WordText;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenParameter;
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
use winnow::error::ContextError;
use winnow::error::ErrMode;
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
impl From<SourceExtent> for QuerySpan {
    fn from(SourceExtent(range): SourceExtent) -> Self {
        QuerySpan {
            start: range.start.into(),
            end: range.end.into(),
        }
    }
}

/// Read operations, literals, operands and names.
#[derive(Debug)]
pub(super) struct QueryTokensService<I> {
    /// Root-selected instrumentation.
    instruments: I,
}
impl<I: Instruments> QueryTokensService<I> {
    /// Record operation calls with the selected instruments.
    #[must_use = "use this reader for syntax operations"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<'i, I: Instruments> QueryTokensServicePort<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>
    for QueryTokensService<I>
{
    fn operand(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenOperand> {
        let parse_parameter = |cursor: &mut LocatingSlice<_>| self.parameter(cursor);
        let parse_string = |cursor: &mut LocatingSlice<_>| self.string(cursor);
        let parse_number = |cursor: &mut LocatingSlice<_>| self.number(cursor);
        let parse_function = |cursor: &mut LocatingSlice<_>| self.function(cursor);
        let parse_column_reference = |cursor: &mut LocatingSlice<_>| self.column_reference(cursor);
        combinator::alt((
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
            combinator::terminated(
                combinator::alt((
                    self.keyword(Keyword::Concat).value(WrittenFunction::Concat),
                    self.keyword(Keyword::Pascal).value(WrittenFunction::Pascal),
                    self.keyword(Keyword::Camel).value(WrittenFunction::Camel),
                    self.keyword(Keyword::Snake).value(WrittenFunction::Snake),
                    self.keyword(Keyword::Kebab).value(WrittenFunction::Kebab),
                    self.keyword(Keyword::Lower).value(WrittenFunction::Lower),
                )),
                (multispace0, '(', multispace0),
            ),
            combinator::terminated(
                combinator::separated(1.., parse_operand, (multispace0, ',', multispace0)),
                (multispace0, ')'),
            ),
        )
            .with_span()
            .parse_next(input)?;
        Ok(WrittenApplied {
            function,
            arguments,
            span: SourceExtent(span).into(),
        })
    }
    fn column_reference(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ColumnReference> {
        let parse_name_or_string = |cursor: &mut LocatingSlice<_>| self.name_or_string(cursor);
        let can_qualify = !input.starts_with('"');
        let name = self.name_or_string(input)?;
        if can_qualify
            && input.starts_with('.')
            && let Some(column) = combinator::opt(combinator::preceded('.', parse_name_or_string))
                .parse_next(input)?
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
                combinator::terminated(parse_word, (multispace0, '(', multispace0)),
                combinator::terminated(
                    combinator::separated(0.., parse_argument, (multispace0, ',', multispace0)),
                    (multispace0, combinator::opt((',', multispace0)), ')'),
                ),
            )
                .with_span()
                .parse_next(input)?;
            Ok(Call {
                name: OperationName(Box::from(name.0)),
                arguments,
                span: SourceExtent(span).into(),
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
        combinator::alt((parse_quoted, parse_word)).parse_next(input)
    }
    fn quoted(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        combinator::delimited('"', token::take_till(0.., '"'), '"')
            .map(BareWord)
            .parse_next(input)
    }
    fn string(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenLiteral> {
        let parse_quoted = |cursor: &mut LocatingSlice<_>| self.quoted(cursor);
        parse_quoted
            .map(|value| WrittenLiteral(Box::from(value.0)))
            .parse_next(input)
    }
    fn word(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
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
    fn keyword(
        &self,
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
    fn mark(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        move |input| {
            ryo_ql_syntax_constants::mark_text(expected)
                .map(BareWord)
                .parse_next(input)
        }
    }
}
impl<I: Instruments> QueryTokensService<I> {
    fn argument<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<Argument> {
        let parse_name_or_string = |cursor: &mut LocatingSlice<_>| self.name_or_string(cursor);
        let parse_value = |cursor: &mut LocatingSlice<_>| self.value(cursor);
        let (name, value) = (
            combinator::terminated(
                parse_name_or_string,
                (multispace0, combinator::alt(('=', ':')), multispace0),
            ),
            parse_value,
        )
            .parse_next(input)?;
        Ok(Argument {
            name: ArgumentName(Box::from(name.0)),
            value,
        })
    }
    fn value<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ArgumentValue> {
        let parse_string = |cursor: &mut LocatingSlice<_>| self.string(cursor);
        let parse_number = |cursor: &mut LocatingSlice<_>| self.number(cursor);
        let parse_parameter = |cursor: &mut LocatingSlice<_>| self.parameter(cursor);
        let parse_value = |cursor: &mut LocatingSlice<_>| self.value(cursor);
        let parse_argument = |cursor: &mut LocatingSlice<_>| self.argument(cursor);
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        combinator::alt((
            parse_string.map(ArgumentValue::Text),
            parse_number.map(ArgumentValue::Number),
            parse_parameter.map(ArgumentValue::Parameter),
            combinator::delimited(
                ('[', multispace0),
                combinator::separated(0.., parse_value, (multispace0, ',', multispace0)),
                (multispace0, ']'),
            )
            .map(ArgumentValue::List),
            combinator::delimited(
                ('{', multispace0),
                combinator::separated(0.., parse_argument, (multispace0, ',', multispace0)),
                (multispace0, '}'),
            )
            .map(ArgumentValue::Map),
            parse_word.map(|word| ArgumentValue::Word(WordText(Box::from(word.0)))),
        ))
        .parse_next(input)
    }
    fn parameter<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenParameter> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        combinator::preceded('$', parse_word)
            .map(|name| WrittenParameter(Box::from(name.0)))
            .parse_next(input)
    }
}

/// Type family used by all productions in a grammar.
pub trait QueryTokensEnv: Send + Sync {
    /// Current input position.
    type Cursor<'i>;
    /// Recoverable or committed failure.
    type Fault;
}

impl QueryTokensEnv for QueryGrammar {
    type Cursor<'i> = LocatingSlice<&'i str>;
    type Fault = ErrMode<ContextError>;
}
