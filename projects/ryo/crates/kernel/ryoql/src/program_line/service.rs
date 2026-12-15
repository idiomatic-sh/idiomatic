//! Read declarations, steps and outputs in a root or fragment document.
use super::interface::{DeclarationGrammar, ProgramLines};
use super::types::{FragmentLine, ProgramLine};
use crate::check::types::ObservationName;
use crate::program::types::{
    FragmentInput, FragmentReturn, ImportDeclaration, LetStep, ParameterDeclaration,
    RelationSignature, SignatureColumn, WrittenEmit, WrittenObservation,
};
use crate::query_syntax::interface::QueryExpressions;
use crate::query_tokens::interface::QueryTokens;
use crate::query_tokens::types::{Attribution, SourceExtent, StepIdentified, StepName};
use crate::ryo_ql_syntax::constants::Keyword;
use crate::ryo_ql_syntax::types::{StepSpelling, TypeName, WrittenName, WrittenParameter};
use instrumentation::Instruments;
use ryo_table::table::types::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::error::{ContextError, ErrMode};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
use winnow::{combinator, token};

/// Read one root or fragment statement.
#[derive(Debug)]
pub struct ProgramLineService<Expressions, Tokens, I> {
    /// Expressions in let statements.
    expressions: Expressions,
    /// Lexical grammar.
    tokens: Tokens,
    /// Root-selected instrumentation.
    instruments: I,
}
impl<Expressions, Tokens, I: Instruments> ProgramLineService<Expressions, Tokens, I> {
    /// Retain the expression and token readers for all statements.
    #[must_use = "use this reader for syntax operations"]
    pub const fn new(expressions: Expressions, tokens: Tokens, instruments: I) -> Self {
        Self {
            expressions,
            tokens,
            instruments,
        }
    }
}
impl<
    'i,
    Expressions: QueryExpressions<LocatingSlice<&'i str>, ErrMode<ContextError>>,
    Tokens: QueryTokens<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>,
    I: Instruments,
> ProgramLines<LocatingSlice<&'i str>, ErrMode<ContextError>>
    for ProgramLineService<Expressions, Tokens, I>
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
    'i,
    Expressions: QueryExpressions<LocatingSlice<&'i str>, ErrMode<ContextError>>,
    Tokens: QueryTokens<'i, LocatingSlice<&'i str>, ErrMode<ContextError>>,
    I: Instruments,
> DeclarationGrammar<LocatingSlice<&'i str>, ErrMode<ContextError>>
    for ProgramLineService<Expressions, Tokens, I>
{
    fn fragment_input_line(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentInput> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let parse_relation_signature =
            |cursor: &mut LocatingSlice<_>| self.relation_signature(cursor);
        let ((name, relation), span) = combinator::delimited(
            (self.tokens.keyword(Keyword::Input), multispace1),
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
    fn fragment_output_line(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentLine> {
        let parse_relation_signature =
            |cursor: &mut LocatingSlice<_>| self.relation_signature(cursor);
        combinator::delimited(
            (self.tokens.keyword(Keyword::Output), multispace1),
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
    fn relation_signature(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<RelationSignature> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let (columns, span) = combinator::delimited(
            (
                self.tokens.keyword(Keyword::Relation),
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
    fn fragment_return_line(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<FragmentReturn> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let (step, span) = combinator::delimited(
            (self.tokens.keyword(Keyword::Return), multispace1),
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
    fn observe_line(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenObservation> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let parse_name_or_string =
            |cursor: &mut LocatingSlice<_>| self.tokens.name_or_string(cursor);
        let ((step, name), span) = combinator::delimited(
            (self.tokens.keyword(Keyword::Observe), multispace1),
            (
                combinator::terminated(
                    parse_word,
                    (multispace1, self.tokens.keyword(Keyword::As), multispace1),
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
    fn import_line(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<ImportDeclaration> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let parse_string = |cursor: &mut LocatingSlice<_>| self.tokens.string(cursor);
        let ((alias, module), span) = combinator::delimited(
            (self.tokens.keyword(Keyword::Import), multispace1),
            (
                combinator::terminated(
                    parse_word,
                    (multispace1, self.tokens.keyword(Keyword::From), multispace1),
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
    fn parameter_line(
        &self,
        input: &mut LocatingSlice<&'i str>,
    ) -> ModalResult<ParameterDeclaration> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let ((name, kind), span) = combinator::delimited(
            (self.tokens.keyword(Keyword::Param), multispace1),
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
    fn emit_line(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<WrittenEmit> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let parse_name_or_string =
            |cursor: &mut LocatingSlice<_>| self.tokens.name_or_string(cursor);
        let point = concat!(module_path!(), stringify!(::emit_line)).into();
        self.instruments.measure(point, || {
            let ((step, subject, key), span) = combinator::delimited(
                (self.tokens.keyword(Keyword::Emit), multispace1),
                (
                    combinator::terminated(
                        parse_word,
                        (
                            multispace1,
                            self.tokens.keyword(Keyword::Subject),
                            multispace1,
                        ),
                    ),
                    combinator::terminated(
                        parse_name_or_string.map(|name| ColumnName::from(String::from(name.0))),
                        (multispace1, self.tokens.keyword(Keyword::Key), multispace0),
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
    fn step_line(&self, input: &mut LocatingSlice<&'i str>) -> ModalResult<LetStep> {
        let parse_word = |cursor: &mut LocatingSlice<_>| self.tokens.word(cursor);
        let ((name, expression), span) = combinator::delimited(
            (self.tokens.keyword(Keyword::Let), multispace1),
            (
                combinator::terminated(parse_word, (multispace0, '=', multispace0)),
                |cursor: &mut LocatingSlice<_>| self.expressions.expression(cursor),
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
