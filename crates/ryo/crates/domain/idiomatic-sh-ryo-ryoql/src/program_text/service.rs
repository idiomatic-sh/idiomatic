//! Read complete root and fragment documents with their written steps and identities.
use crate::program::service::{identified, identity_of};
use crate::program::types::{FragmentProgram, LetStep, WrittenProgram};
use crate::program_line::service::{FragmentLine, ProgramLine, fragment_line, line};
use crate::query_syntax::types::{Expression, Joining, QuerySource, SourceReference};
use crate::query_tokens::types::{Attribution, Linking, StepName};
use crate::query_tokens::types::{ByteOffset, QuerySpan, StepIdentity};
use crate::syntax::constants::expectation;
use crate::syntax::errors::SyntaxError;
use winnow::ascii::multispace0;
use winnow::combinator::{eof, opt};
use winnow::prelude::*;
use winnow::stream::LocatingSlice;
/// Converts a parser failure into a source span and user-facing message.
pub(crate) fn unreadable(
    error: &winnow::error::ParseError<LocatingSlice<&'_ str>, winnow::error::ContextError>,
) -> SyntaxError {
    let said = error.inner().to_string();
    SyntaxError::Unreadable {
        span: QuerySpan {
            start: ByteOffset::from(error.offset()),
            end: ByteOffset::from(error.offset()),
        },
        message: if said.is_empty() {
            expectation().to_owned().into()
        } else {
            said.into()
        },
    }
}

/// The whole text: lines until the end, put together as parameters, steps and the one `emit`.
pub(crate) fn program(input: &mut LocatingSlice<&'_ str>) -> ModalResult<WrittenProgram> {
    let mut parameters = Vec::new();
    let mut imports = Vec::new();
    let mut steps = Vec::new();
    let mut emit = None;
    let mut observations = Vec::new();
    loop {
        multispace0.void().parse_next(input)?;
        if opt(eof).parse_next(input)?.is_some() {
            break;
        }
        match line.parse_next(input)? {
            ProgramLine::Import(import) => imports.push(import),
            ProgramLine::Parameter(parameter) => parameters.push(parameter),
            ProgramLine::Step(step) => steps.push(step),
            ProgramLine::Observe(output) => observations.push(output),
            ProgramLine::Emit(found) => {
                if emit.replace(found).is_some() {
                    return Err(winnow::error::ErrMode::Cut(
                        winnow::error::ContextError::new(),
                    ));
                }
            }
        }
    }
    match emit {
        Some(mut emit) => {
            assign_step_identities(&mut steps, &mut emit.step);
            for output in &mut observations {
                output.step.1 = identified(
                    steps
                        .iter()
                        .rev()
                        .find(|step| step.name.0 == output.step.0)
                        .and_then(|step| identity_of(step.name.1)),
                );
            }
            Ok(WrittenProgram {
                linked: Linking::Unlinked,
                imports,
                origins: Vec::new(),
                fragment_contracts: Vec::new(),
                step_origins: std::collections::BTreeMap::new(),
                observations,
                emit_origin: Attribution::Unlocated,
                parameters,
                steps,
                emit,
            })
        }
        None => Err(winnow::error::ErrMode::Cut(
            winnow::error::ContextError::new(),
        )),
    }
}

/// A fragment module document: signature, steps and the one returned step.
pub(crate) fn fragment_program(input: &mut LocatingSlice<&'_ str>) -> ModalResult<FragmentProgram> {
    let mut imports = Vec::new();
    let mut inputs = Vec::new();
    let mut parameters = Vec::new();
    let mut output = None;
    let mut output_span = None;
    let mut steps = Vec::new();
    let mut result = None;
    loop {
        multispace0.void().parse_next(input)?;
        if opt(eof).parse_next(input)?.is_some() {
            break;
        }
        match fragment_line.parse_next(input)? {
            FragmentLine::Import(value) => imports.push(value),
            FragmentLine::Input(value) => inputs.push(value),
            FragmentLine::Parameter(value) => parameters.push(value),
            FragmentLine::Output {
                signature: value,
                span,
            } => {
                if output.replace(value).is_some() || output_span.replace(span).is_some() {
                    return Err(winnow::error::ErrMode::Cut(
                        winnow::error::ContextError::new(),
                    ));
                }
            }
            FragmentLine::Step(value) => steps.push(value),
            FragmentLine::Return(value) => {
                if result.replace(value).is_some() {
                    return Err(winnow::error::ErrMode::Cut(
                        winnow::error::ContextError::new(),
                    ));
                }
            }
        }
    }
    match (output, output_span, result) {
        (Some(output), Some(output_span), Some(mut result)) => {
            assign_step_identities(&mut steps, &mut result.step);
            Ok(FragmentProgram {
                imports,
                inputs,
                parameters,
                output,
                output_span,
                steps,
                result,
            })
        }
        (None, _, _) | (Some(_), None, _) | (Some(_), Some(_), None) => Err(
            winnow::error::ErrMode::Cut(winnow::error::ContextError::new()),
        ),
    }
}

/// Gives each definition a source-local identity and binds preceding-step references to that
/// identity. Unknown and forward references remain unresolved for validation.
/// Assigns each local step an identity and resolves only preceding local references.
fn assign_step_identities(steps: &mut [LetStep], result: &mut StepName) {
    for (place, step) in steps.iter_mut().enumerate() {
        step.name.1 = identified(Some(StepIdentity::from(
            u64::try_from(place).unwrap_or(u64::MAX),
        )));
    }
    for place in 0..steps.len() {
        let (preceding, current) = steps.split_at_mut(place);
        if let Some(step) = current.first_mut() {
            match &mut step.expression {
                Expression::Select(select) => {
                    resolve_source_step(&mut select.from, preceding);
                    if let Joining::Joined(join) = &mut select.join {
                        resolve_source_step(&mut join.source, preceding);
                    }
                }
                Expression::Call(_) => {}
            }
        }
    }
    result.1 = identified(
        steps
            .iter()
            .rev()
            .find(|candidate| candidate.name.0 == result.0)
            .and_then(|candidate| identity_of(candidate.name.1)),
    );
}

/// Resolves a step source only when an earlier definition with that name exists.
fn resolve_source_step(source: &mut QuerySource, preceding: &[LetStep]) {
    if let SourceReference::Step(reference) = &mut source.reference {
        reference.1 = identified(
            preceding
                .iter()
                .rev()
                .find(|candidate| candidate.name.0 == reference.0)
                .and_then(|candidate| identity_of(candidate.name.1)),
        );
    }
}
