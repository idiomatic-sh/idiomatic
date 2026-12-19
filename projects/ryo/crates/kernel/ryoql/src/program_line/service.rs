//! Read declarations, steps and outputs in a root or fragment document.
use super::interface::ProgramLineServicePort;
use crate::program::types::{
    FragmentInput, FragmentReturn, ImportDeclaration, LetStep, ParameterDeclaration,
    RelationSignature, SignatureColumn, WrittenEmit, WrittenObservation,
};
use crate::program_line::types::{FragmentLine, ProgramLine};
use crate::query_syntax::interface::QuerySyntaxServicePort;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::BareWord;
use crate::query_tokens::types::GrammarFault;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::{
    Attribution, Keyword, ObservationName, ParsedSpan, SourceExtent, StepIdentified, StepName,
    StepSpelling, TypeName, WrittenName, WrittenParameter,
};
use crate::ryo_ql_syntax::constants as ryo_ql_syntax_constants;
use instrumentation::Instruments;
use ryo_table::table::types::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
use winnow::{combinator, token};

/// Read one root or fragment statement.
#[derive(Debug)]
pub(super) struct ProgramLineService<D> {
    /// Grammar components selected at construction.
    readers: D,
}
/// Retained grammar collaborators.
#[derive(Debug)]
pub(super) struct ProgramLineReaders<Expressions, Tokens, I> {
    /// Expressions in let statements.
    expressions: Expressions,
    /// Lexical grammar.
    tokens: Tokens,
    /// Root-selected instrumentation.
    instruments: I,
}
impl<Expressions, Tokens, I: Instruments>
    ProgramLineService<ProgramLineReaders<Expressions, Tokens, I>>
{
    /// Retain the expression and token readers for all statements.
    #[must_use = "use this reader for syntax operations"]
    pub(super) const fn new(expressions: Expressions, tokens: Tokens, instruments: I) -> Self {
        Self {
            readers: ProgramLineReaders {
                expressions,
                tokens,
                instruments,
            },
        }
    }
}
impl<
    'i,
    Expressions: for<'s> QuerySyntaxServicePort<QueryCursor<'s>, GrammarFault>,
    Tokens: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
    I: Instruments,
> ProgramLineServicePort<QueryCursor<'i>, GrammarFault>
    for ProgramLineService<ProgramLineReaders<Expressions, Tokens, I>>
{
    fn line(&self, input: &mut QueryCursor<'i>) -> Result<ProgramLine, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.parse_line(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
    fn fragment_line(&self, input: &mut QueryCursor<'i>) -> Result<FragmentLine, GrammarFault> {
        let mut stream = ryo_ql_syntax_constants::stream(*input)?;
        let result = self.parse_fragment_line(&mut stream);
        ryo_ql_syntax_constants::finish(input, stream, result)
    }
}
impl<
    Expressions: for<'i> QuerySyntaxServicePort<QueryCursor<'i>, GrammarFault>,
    Tokens: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
> ProgramLineService<ProgramLineReaders<Expressions, Tokens, I>>
{
    /// One line of a program: a parameter declaration, a `let` step or an `emit`.
    fn parse_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<ProgramLine> {
        let parse_import_line = |cursor: &mut LocatingSlice<_>| self.import_line(cursor);
        let parse_parameter_line = |cursor: &mut LocatingSlice<_>| self.parameter_line(cursor);
        let parse_observe_line = |cursor: &mut LocatingSlice<_>| self.observe_line(cursor);
        combinator::alt((
            parse_import_line.map(ProgramLine::Import),
            parse_parameter_line.map(ProgramLine::Parameter),
            (|cursor: &mut LocatingSlice<_>| self.step_line(cursor)).map(ProgramLine::Step),
            parse_observe_line.map(ProgramLine::Observe),
            (|cursor: &mut LocatingSlice<_>| self.emit_line(cursor)).map(ProgramLine::Emit),
        ))
        .parse_next(input)
    }
    /// Parses one import, signature, declaration, step, or return line in a module.
    fn parse_fragment_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<FragmentLine> {
        let parse_import_line = |cursor: &mut LocatingSlice<_>| self.import_line(cursor);
        let parse_fragment_input_line =
            |cursor: &mut LocatingSlice<_>| self.fragment_input_line(cursor);
        let parse_parameter_line = |cursor: &mut LocatingSlice<_>| self.parameter_line(cursor);
        let parse_fragment_output_line =
            |cursor: &mut LocatingSlice<_>| self.fragment_output_line(cursor);
        let parse_fragment_return_line =
            |cursor: &mut LocatingSlice<_>| self.fragment_return_line(cursor);
        combinator::alt((
            parse_import_line.map(FragmentLine::Import),
            parse_fragment_input_line.map(FragmentLine::Input),
            parse_parameter_line.map(FragmentLine::Parameter),
            parse_fragment_output_line,
            (|cursor: &mut LocatingSlice<_>| self.step_line(cursor)).map(FragmentLine::Step),
            parse_fragment_return_line.map(FragmentLine::Return),
        ))
        .parse_next(input)
    }
    /// `input candidates: relation<id: node, file: file, span: span>;`.
    fn fragment_input_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<FragmentInput> {
        let parse_word = self.word();
        let parse_relation_signature =
            |cursor: &mut LocatingSlice<_>| self.relation_signature(cursor);
        let ((name, relation), span) = combinator::delimited(
            (self.keyword(Keyword::Input), multispace1),
            (
                combinator::terminated(parse_word, (multispace0, ':', multispace0)),
                parse_relation_signature,
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(FragmentInput {
            name: WrittenName(Box::from(name.0)),
            relation,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `output relation<id: node, file: file, span: span>;`.
    fn fragment_output_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<FragmentLine> {
        let parse_relation_signature =
            |cursor: &mut LocatingSlice<_>| self.relation_signature(cursor);
        combinator::delimited(
            (self.keyword(Keyword::Output), multispace1),
            parse_relation_signature,
            (multispace0, ';'),
        )
        .with_span()
        .map(|(signature, span)| FragmentLine::Output {
            signature,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
        .parse_next(input)
    }
    /// Parses an ordered relation signature with byte spans for each declared column.
    fn relation_signature(
        &self,
        input: &mut LocatingSlice<&str>,
    ) -> ModalResult<RelationSignature> {
        let parse_word = self.word();
        let (columns, span) = combinator::delimited(
            (
                self.keyword(Keyword::Relation),
                multispace0,
                '<',
                multispace0,
            ),
            combinator::separated(
                1..,
                (
                    combinator::terminated(parse_word, (multispace0, ':', multispace0)),
                    parse_word,
                )
                    .with_span()
                    .map(|((name, kind), span)| SignatureColumn {
                        name: ColumnName::from(name.0.to_owned()),
                        kind: TypeName(Box::from(kind.0)),
                        span: ParsedSpan::from(SourceExtent(span)).0,
                    }),
                (multispace0, ',', multispace0),
            ),
            (multispace0, '>'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(RelationSignature {
            columns,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `return step;`.
    fn fragment_return_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<FragmentReturn> {
        let parse_word = self.word();
        let (step, span) = combinator::delimited(
            (self.keyword(Keyword::Return), multispace1),
            parse_word
                .map(|name| StepName(StepSpelling(name.0.into()), StepIdentified::Unassigned)),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(FragmentReturn {
            step,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `observe matched as "usage";`: a semantic output that never becomes a diagnostic by itself.
    fn observe_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenObservation> {
        let parse_word = self.word();
        let parse_name_or_string = self.name_or_string();
        let ((step, name), span) = combinator::delimited(
            (self.keyword(Keyword::Observe), multispace1),
            (
                combinator::terminated(
                    parse_word,
                    (multispace1, self.keyword(Keyword::As), multispace1),
                ),
                parse_name_or_string,
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(WrittenObservation {
            step: StepName(StepSpelling(step.0.into()), StepIdentified::Unassigned),
            name: ObservationName(Box::from(name.0)),
            span: ParsedSpan::from(SourceExtent(span)).0,
            origin: Attribution::Unlocated,
        })
    }
    /// `import suppress from "shared/suppress";`.
    fn import_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<ImportDeclaration> {
        let parse_word = self.word();
        let parse_string = self.string();
        let ((alias, module), span) = combinator::delimited(
            (self.keyword(Keyword::Import), multispace1),
            (
                combinator::terminated(
                    parse_word,
                    (multispace1, self.keyword(Keyword::From), multispace1),
                ),
                parse_string,
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(ImportDeclaration {
            alias: WrittenName(Box::from(alias.0)),
            module,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `param max-lines: integer;`.
    fn parameter_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<ParameterDeclaration> {
        let parse_word = self.word();
        let ((name, kind), span) = combinator::delimited(
            (self.keyword(Keyword::Param), multispace1),
            (
                combinator::terminated(parse_word, (multispace0, ':', multispace0)),
                token::take_while(1.., ('a'..='z', 'A'..='Z', '0'..='9', '<', '>', '-', '_')),
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(ParameterDeclaration {
            parameter: WrittenParameter(Box::from(name.0)),
            kind: TypeName(Box::from(kind)),
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
    }
    /// `emit step subject column key(columns);`.
    fn emit_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<WrittenEmit> {
        let parse_word = self.word();
        let parse_name_or_string = self.name_or_string();
        let point = concat!(module_path!(), stringify!(::emit_line)).into();
        self.readers.instruments.measure(point, || {
            let ((step, subject, key), span) = combinator::delimited(
                (self.keyword(Keyword::Emit), multispace1),
                (
                    combinator::terminated(
                        parse_word,
                        (multispace1, self.keyword(Keyword::Subject), multispace1),
                    ),
                    combinator::terminated(
                        parse_name_or_string.map(|name| ColumnName::from(String::from(name.0))),
                        (multispace1, self.keyword(Keyword::Key), multispace0),
                    ),
                    combinator::delimited(
                        ('(', multispace0),
                        combinator::separated(
                            1..,
                            parse_name_or_string.map(|name| ColumnName::from(String::from(name.0))),
                            (multispace0, ',', multispace0),
                        ),
                        (multispace0, ')'),
                    ),
                ),
                (multispace0, ';'),
            )
            .with_span()
            .parse_next(input)?;
            let key: Vec<ColumnName> = key;
            Ok(WrittenEmit {
                step: StepName(StepSpelling(step.0.into()), StepIdentified::Unassigned),
                subject,
                key,
                span: ParsedSpan::from(SourceExtent(span)).0,
            })
        })
    }
    /// `let name = expression;`.
    fn step_line(&self, input: &mut LocatingSlice<&str>) -> ModalResult<LetStep> {
        let parse_word = self.word();
        let ((name, expression), span) = combinator::delimited(
            (self.keyword(Keyword::Let), multispace1),
            (
                combinator::terminated(parse_word, (multispace0, '=', multispace0)),
                |cursor: &mut LocatingSlice<_>| {
                    let mut at = QueryCursor::from(*cursor);
                    let result = self.readers.expressions.expression(&mut at);
                    ryo_ql_syntax_constants::advance(cursor, at, result)
                },
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(LetStep {
            name: StepName(StepSpelling(name.0.into()), StepIdentified::Unassigned),
            expression,
            span: ParsedSpan::from(SourceExtent(span)).0,
        })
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
