//! Read declarations, steps and outputs in a root or fragment document.
use crate::program::types::{
    FragmentInput, FragmentReturn, ImportDeclaration, LetStep, ParameterDeclaration,
    RelationSignature, SignatureColumn, WrittenEmit, WrittenObservation,
};
use crate::query_syntax::service::ExpressionReader;
use crate::query_tokens::service::token_span;
use crate::query_tokens::service::{keyword, name_or_string, string, word};
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::{Attribution, StepIdentified, StepName};
use crate::syntax::constants::Keyword;
use instrumentation::Instruments;
use winnow::stream::LocatingSlice;

use ryo_table::ColumnName;
use winnow::ascii::{multispace0, multispace1};
use winnow::combinator::{alt, delimited, separated, terminated};
use winnow::prelude::*;
use winnow::token::take_while;
/// One line of a program, before the lines are put together.
pub(crate) enum ProgramLine {
    /// An import declaration.
    Import(ImportDeclaration),
    /// A `param` line: a parameter the program is given.
    Parameter(ParameterDeclaration),
    /// A `let` line: a step that makes rows.
    Step(LetStep),
    /// A separately named semantic output.
    Observe(WrittenObservation),
    /// The `emit` line: the step whose rows are the findings.
    Emit(WrittenEmit),
}

/// One fragment module line before the module document is assembled.
pub(crate) enum FragmentLine {
    /// A module dependency declaration.
    Import(ImportDeclaration),
    /// A declared relation input.
    Input(FragmentInput),
    /// A scalar parameter declaration.
    Parameter(ParameterDeclaration),
    /// The module output signature and its source span.
    Output {
        /// The declared columns.
        signature: RelationSignature,
        /// Where the declaration is written.
        span: QuerySpan,
    },
    /// A module-local step definition.
    Step(LetStep),
    /// The returned module step.
    Return(FragmentReturn),
}

/// `input candidates: relation<id: node, file: file, span: span>;`.
pub(crate) fn fragment_input_line(
    input: &mut LocatingSlice<&'_ str>,
) -> ModalResult<FragmentInput> {
    let ((name, relation), span) = delimited(
        (keyword(Keyword::Input), multispace1),
        (
            terminated(word, (multispace0, ':', multispace0)),
            relation_signature,
        ),
        (multispace0, ';'),
    )
    .with_span()
    .parse_next(input)?;
    Ok(FragmentInput {
        name: crate::program::service::owned::<crate::syntax::types::WrittenName>(Box::from(
            name.0,
        )),
        relation,
        span: token_span(span),
    })
}

/// `output relation<id: node, file: file, span: span>;`.
pub(crate) fn fragment_output_line(
    input: &mut LocatingSlice<&'_ str>,
) -> ModalResult<FragmentLine> {
    delimited(
        (keyword(Keyword::Output), multispace1),
        relation_signature,
        (multispace0, ';'),
    )
    .with_span()
    .map(|(signature, span)| FragmentLine::Output {
        signature,
        span: token_span(span),
    })
    .parse_next(input)
}

/// Parses an ordered relation signature with byte spans for each declared column.
pub(crate) fn relation_signature(
    input: &mut LocatingSlice<&'_ str>,
) -> ModalResult<RelationSignature> {
    let (columns, span) = delimited(
        (keyword(Keyword::Relation), multispace0, '<', multispace0),
        separated(
            1..,
            (terminated(word, (multispace0, ':', multispace0)), word)
                .with_span()
                .map(|((name, kind), span)| SignatureColumn {
                    name: ColumnName::from(name.0.to_owned()),
                    kind: crate::program::service::owned::<crate::syntax::types::TypeName>(
                        Box::from(kind.0),
                    ),
                    span: token_span(span),
                }),
            (multispace0, ',', multispace0),
        ),
        (multispace0, '>'),
    )
    .with_span()
    .parse_next(input)?;
    Ok(RelationSignature {
        columns,
        span: token_span(span),
    })
}

/// `return step;`.
pub(crate) fn fragment_return_line(
    input: &mut LocatingSlice<&'_ str>,
) -> ModalResult<FragmentReturn> {
    let (step, span) = delimited(
        (keyword(Keyword::Return), multispace1),
        word.map(|name| {
            StepName(
                crate::program::service::owned::<crate::syntax::types::StepSpelling>(name.0.into()),
                StepIdentified::Unassigned,
            )
        }),
        (multispace0, ';'),
    )
    .with_span()
    .parse_next(input)?;
    Ok(FragmentReturn {
        step,
        span: token_span(span),
    })
}

/// `observe matched as "usage";`: a semantic output that never becomes a diagnostic by itself.
pub(crate) fn observe_line(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenObservation> {
    let ((step, name), span) = delimited(
        (keyword(Keyword::Observe), multispace1),
        (
            terminated(word, (multispace1, keyword(Keyword::As), multispace1)),
            name_or_string,
        ),
        (multispace0, ';'),
    )
    .with_span()
    .parse_next(input)?;
    Ok(WrittenObservation {
        step: StepName(
            crate::program::service::owned::<crate::syntax::types::StepSpelling>(step.0.into()),
            StepIdentified::Unassigned,
        ),
        name: crate::program::service::owned::<crate::check::types::ObservationName>(Box::from(
            name.0,
        )),
        span: token_span(span),
        origin: Attribution::Unlocated,
    })
}

/// `import suppress from "shared/suppress";`.
pub(crate) fn import_line(input: &mut LocatingSlice<&'_ str>) -> ModalResult<ImportDeclaration> {
    let ((alias, module), span) = delimited(
        (keyword(Keyword::Import), multispace1),
        (
            terminated(word, (multispace1, keyword(Keyword::From), multispace1)),
            string,
        ),
        (multispace0, ';'),
    )
    .with_span()
    .parse_next(input)?;
    Ok(ImportDeclaration {
        alias: crate::program::service::owned::<crate::syntax::types::WrittenName>(Box::from(
            alias.0,
        )),
        module,
        span: token_span(span),
    })
}

/// `param max-lines: integer;`.
pub(crate) fn parameter_line(
    input: &mut LocatingSlice<&'_ str>,
) -> ModalResult<ParameterDeclaration> {
    let ((name, kind), span) = delimited(
        (keyword(Keyword::Param), multispace1),
        (
            terminated(word, (multispace0, ':', multispace0)),
            take_while(1.., ('a'..='z', 'A'..='Z', '0'..='9', '<', '>', '-', '_')),
        ),
        (multispace0, ';'),
    )
    .with_span()
    .parse_next(input)?;
    Ok(ParameterDeclaration {
        parameter: crate::program::service::owned::<crate::syntax::types::WrittenParameter>(
            Box::from(name.0),
        ),
        kind: crate::program::service::owned::<crate::syntax::types::TypeName>(Box::from(kind)),
        span: token_span(span),
    })
}

/// Read the declarations of a program or fragment.
pub(crate) struct LineReader<'i, I> {
    /// Instruments supplied by the syntax reader.
    instruments: &'i I,
}
impl<'i, I: Instruments> LineReader<'i, I> {
    /// Borrow the syntax reader's instruments for this document.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// `emit step subject column key(columns);`.
    pub(crate) fn emit_line(&self, input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenEmit> {
        let point = concat!(module_path!(), stringify!(::emit_line)).into();
        self.instruments.measure(point, || {
            let ((step, subject, key), span) = delimited(
                (keyword(Keyword::Emit), multispace1),
                (
                    terminated(word, (multispace1, keyword(Keyword::Subject), multispace1)),
                    terminated(
                        name_or_string.map(|name| ColumnName::from(String::from(name.0))),
                        (multispace1, keyword(Keyword::Key), multispace0),
                    ),
                    delimited(
                        ('(', multispace0),
                        separated(
                            1..,
                            name_or_string.map(|name| ColumnName::from(String::from(name.0))),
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
                step: StepName(
                    crate::program::service::owned::<crate::syntax::types::StepSpelling>(
                        step.0.into(),
                    ),
                    StepIdentified::Unassigned,
                ),
                subject,
                key,
                span: token_span(span),
            })
        })
    }
    /// One line of a program: a parameter declaration, a `let` step or an `emit`.
    pub(crate) fn line(&self, input: &mut LocatingSlice<&'_ str>) -> ModalResult<ProgramLine> {
        alt((
            import_line.map(ProgramLine::Import),
            parameter_line.map(ProgramLine::Parameter),
            (|cursor: &mut LocatingSlice<&str>| self.step_line(cursor)).map(ProgramLine::Step),
            observe_line.map(ProgramLine::Observe),
            (|cursor: &mut LocatingSlice<&str>| self.emit_line(cursor)).map(ProgramLine::Emit),
        ))
        .parse_next(input)
    }
    /// `let name = expression;`.
    pub(crate) fn step_line(&self, input: &mut LocatingSlice<&'_ str>) -> ModalResult<LetStep> {
        let ((name, expression), span) = delimited(
            (keyword(Keyword::Let), multispace1),
            (
                terminated(word, (multispace0, '=', multispace0)),
                |cursor: &mut LocatingSlice<&str>| {
                    ExpressionReader::new(self.instruments).expression(cursor)
                },
            ),
            (multispace0, ';'),
        )
        .with_span()
        .parse_next(input)?;
        Ok(LetStep {
            name: StepName(
                crate::program::service::owned::<crate::syntax::types::StepSpelling>(name.0.into()),
                StepIdentified::Unassigned,
            ),
            expression,
            span: token_span(span),
        })
    }
    /// Parses one import, signature, declaration, step, or return line in a module.
    pub(crate) fn fragment_line(
        &self,
        input: &mut LocatingSlice<&'_ str>,
    ) -> ModalResult<FragmentLine> {
        alt((
            import_line.map(FragmentLine::Import),
            fragment_input_line.map(FragmentLine::Input),
            parameter_line.map(FragmentLine::Parameter),
            fragment_output_line,
            (|cursor: &mut LocatingSlice<&str>| self.step_line(cursor)).map(FragmentLine::Step),
            fragment_return_line.map(FragmentLine::Return),
        ))
        .parse_next(input)
    }
}
