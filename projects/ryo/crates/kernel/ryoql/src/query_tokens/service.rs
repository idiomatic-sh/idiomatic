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
impl<'i, I: Instruments> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>
    for QueryTokensService<I>
{
    fn operand(&self, input: &mut QueryCursor<'i>) -> Result<WrittenOperand, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.operand(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn function(&self, input: &mut QueryCursor<'i>) -> Result<WrittenApplied, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.function(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn column_reference(
        &self,
        input: &mut QueryCursor<'i>,
    ) -> Result<ColumnReference, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.column_reference(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn call(&self, input: &mut QueryCursor<'i>) -> Result<Call, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.call(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn number(&self, input: &mut QueryCursor<'i>) -> Result<Integer, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.number(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn name_or_string(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.name_or_string(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn quoted(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.quoted(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn string(&self, input: &mut QueryCursor<'i>) -> Result<WrittenLiteral, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.string(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn word(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.word(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn keyword(
        &self,
        expected: Keyword,
    ) -> impl FnMut(&mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let mut parser = self.keyword(expected);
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
        let mut parser = self.mark(expected);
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

    /// One side of a comparison: a parameter, a text, a number, a function's call or a column.
    fn operand(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenOperand> {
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
    /// `concat(a, b)`, `pascal(pkg)`: a function applied to operands.
    fn function(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenApplied> {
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
    /// `alias.column`, or `column`; a column is a word or a string.
    fn column_reference(&self, input: &mut LocatingSlice<&str>) -> ModalResult<ColumnReference> {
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
    /// `name(argument=value, ...)`.
    fn call(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Call> {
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
    /// A whole number.
    fn number(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Integer> {
        digit1
            .try_map(str::parse::<i64>)
            .map(Integer::from)
            .parse_next(input)
    }
    /// A word, or a string in quotes: how a column or a key is written.
    fn name_or_string<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        let parse_quoted = |cursor: &mut LocatingSlice<_>| self.quoted(cursor);
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        combinator::alt((parse_quoted, parse_word)).parse_next(input)
    }
    /// Borrow a quoted spelling until its owning AST field is known.
    fn quoted<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        combinator::delimited('"', token::take_till(0.., '"'), '"')
            .map(BareWord)
            .parse_next(input)
    }
    /// Store a text literal in the returned AST.
    fn string(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenLiteral> {
        let parse_quoted = |cursor: &mut LocatingSlice<_>| self.quoted(cursor);
        parse_quoted
            .map(|value| WrittenLiteral(Box::from(value.0)))
            .parse_next(input)
    }
    /// Letters, digits, `_` and `-`: `trait-files`, `max-lines`, `emit`.
    fn word<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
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
    /// A mark of more than one character.
    fn mark<'i>(
        &self,
        expected: Mark,
    ) -> impl FnMut(&mut LocatingSlice<&'i str>) -> ModalResult<BareWord<'i>> {
        move |input| {
            ryo_ql_syntax_constants::mark_text(expected)
                .map(BareWord)
                .parse_next(input)
        }
    }
    /// One named argument of a call, `name = value` or `name: value`.
    fn argument(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Argument> {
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
    /// The value of an argument: a text, a number, a parameter, a list, a map or a word.
    fn value(&self, input: &mut LocatingSlice<&str>) -> ModalResult<ArgumentValue> {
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
    /// `$name`.
    fn parameter(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenParameter> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.word(cursor);
        combinator::preceded('$', parse_word)
            .map(|name| WrittenParameter(Box::from(name.0)))
            .parse_next(input)
    }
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
