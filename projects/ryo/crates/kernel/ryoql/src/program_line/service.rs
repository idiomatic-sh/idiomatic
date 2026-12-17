//! Read declarations, steps and outputs in a root or fragment document.
use super::interface::ProgramLineServicePort;
use crate::program::types::{
    FragmentInput, FragmentReturn, ImportDeclaration, LetStep, ParameterDeclaration,
    RelationSignature, SignatureColumn, WrittenEmit, WrittenObservation,
};
use crate::program_line::types::{FragmentLine, ProgramLine};
use crate::query_syntax::interface::QuerySyntaxServicePort;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::types::{
    Attribution, Keyword, ObservationName, QueryGrammar, SourceExtent, StepIdentified, StepName,
    StepSpelling, TypeName, WrittenName, WrittenParameter,
};
use instrumentation::Instruments;
use ryo_table::table::types::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::error::{ContextError, ErrMode};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
use winnow::{combinator, token};

/// Read one root or fragment statement.
#[derive(Debug)]
pub(super) struct ProgramLineService<D> {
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
    Expressions: for<'s> QuerySyntaxServicePort<LocatingSlice<&'s str>, ErrMode<ContextError>>,
    Tokens: for<'s> QueryTokensServicePort<'s, LocatingSlice<&'s str>, ErrMode<ContextError>>,
    I: Instruments,
> ProgramLineServicePort<LocatingSlice<&'i str>, ErrMode<ContextError>>
    for ProgramLineService<ProgramLineReaders<Expressions, Tokens, I>>
{
    fn line(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ProgramLine> {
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
    fn fragment_line(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<FragmentLine> {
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
}
impl<
    Expressions: for<'i> QuerySyntaxServicePort<LocatingSlice<&'i str>, ErrMode<ContextError>>,
    Tokens: for<'i> QueryTokensServicePort<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>,
    I: Instruments,
> ProgramLineService<ProgramLineReaders<Expressions, Tokens, I>>
{
    fn fragment_input_line<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentInput> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let parse_relation_signature =
            |cursor: &mut LocatingSlice<_>| self.relation_signature(cursor);
        let ((name, relation), span) = combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Input), multispace1),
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
            span: SourceExtent(span).into(),
        })
    }
    fn fragment_output_line<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentLine> {
        let parse_relation_signature =
            |cursor: &mut LocatingSlice<_>| self.relation_signature(cursor);
        combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Output), multispace1),
            parse_relation_signature,
            (multispace0, ';'),
        )
        .with_span()
        .map(|(signature, span)| FragmentLine::Output {
            signature,
            span: SourceExtent(span).into(),
        })
        .parse_next(input)
    }
    fn relation_signature<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<RelationSignature> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let (columns, span) = combinator::delimited(
            (
                self.readers.tokens.keyword(Keyword::Relation),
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
                        span: SourceExtent(span).into(),
                    }),
                (multispace0, ',', multispace0),
            ),
            (multispace0, '>'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(RelationSignature {
            columns,
            span: SourceExtent(span).into(),
        })
    }
    fn fragment_return_line<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentReturn> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let (step, span) = combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Return), multispace1),
            parse_word
                .map(|name| StepName(StepSpelling(name.0.into()), StepIdentified::Unassigned)),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(FragmentReturn {
            step,
            span: SourceExtent(span).into(),
        })
    }
    fn observe_line<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<WrittenObservation> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let parse_name_or_string =
            |cursor: &mut LocatingSlice<_>| self.readers.tokens.name_or_string(cursor);
        let ((step, name), span) = combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Observe), multispace1),
            (
                combinator::terminated(
                    parse_word,
                    (
                        multispace1,
                        self.readers.tokens.keyword(Keyword::As),
                        multispace1,
                    ),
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
            span: SourceExtent(span).into(),
            origin: Attribution::Unlocated,
        })
    }
    fn import_line<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<ImportDeclaration> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let parse_string = |cursor: &mut LocatingSlice<_>| self.readers.tokens.string(cursor);
        let ((alias, module), span) = combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Import), multispace1),
            (
                combinator::terminated(
                    parse_word,
                    (
                        multispace1,
                        self.readers.tokens.keyword(Keyword::From),
                        multispace1,
                    ),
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
            span: SourceExtent(span).into(),
        })
    }
    fn parameter_line<'i>(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<ParameterDeclaration> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let ((name, kind), span) = combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Param), multispace1),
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
            span: SourceExtent(span).into(),
        })
    }
    fn emit_line<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenEmit> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let parse_name_or_string =
            |cursor: &mut LocatingSlice<_>| self.readers.tokens.name_or_string(cursor);
        let point = concat!(module_path!(), stringify!(::emit_line)).into();
        self.readers.instruments.measure(point, || {
            let ((step, subject, key), span) = combinator::delimited(
                (self.readers.tokens.keyword(Keyword::Emit), multispace1),
                (
                    combinator::terminated(
                        parse_word,
                        (
                            multispace1,
                            self.readers.tokens.keyword(Keyword::Subject),
                            multispace1,
                        ),
                    ),
                    combinator::terminated(
                        parse_name_or_string.map(|name| ColumnName::from(String::from(name.0))),
                        (
                            multispace1,
                            self.readers.tokens.keyword(Keyword::Key),
                            multispace0,
                        ),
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
                span: SourceExtent(span).into(),
            })
        })
    }
    fn step_line<'i>(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<LetStep> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.readers.tokens.word(cursor);
        let ((name, expression), span) = combinator::delimited(
            (self.readers.tokens.keyword(Keyword::Let), multispace1),
            (
                combinator::terminated(parse_word, (multispace0, '=', multispace0)),
                |cursor: &mut LocatingSlice<_>| self.readers.expressions.expression(cursor),
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(LetStep {
            name: StepName(StepSpelling(name.0.into()), StepIdentified::Unassigned),
            expression,
            span: SourceExtent(span).into(),
        })
    }
}
/// Type family used by all productions in a grammar.
pub trait ProgramLineEnv: Send + Sync {
    /// Current input position.
    type Cursor<'i>;
    /// Recoverable or committed failure.
    type Fault;
}

impl ProgramLineEnv for QueryGrammar {
    type Cursor<'i> = LocatingSlice<&'i str>;
    type Fault = ErrMode<ContextError>;
}
