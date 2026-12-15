//! Replay the two original root programs at their reader boundary.
use super::check;
use super::check::{BASE_INPUTS, Environment};
use crate::fixtures;
use divan::Bencher;
use instrumentation::Instruments;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{
    QueryRequest, QuerySourceId, RyoQlSyntaxService, Syntax as _, SyntaxError, WrittenProgram,
};
use std::hint;
use std::marker::PhantomData;

/// Root-reader workload for the two observed documents.
pub(crate) struct SyntaxReplay<I>(PhantomData<I>);
/// Prepared root documents and their reader.
pub(crate) struct Roots<I: Instruments> {
    /// Parser retained by this workload.
    parser: RyoQlSyntaxService<Environment<I>>,
    /// Original queries in capture order.
    requests: Vec<QueryRequest>,
}
/// Read nonempty observation rows for a named type of original result.
pub(crate) fn expected(capture: &Capture, prefix: &str) -> Result<Vec<String>, ReplayError> {
    let rows: Vec<_> = fixtures::text(capture, "expected.capture")?
        .lines()
        .filter(|line| line.starts_with(prefix))
        .map(str::to_owned)
        .collect();
    if rows.is_empty() {
        return Err(ReplayError::new(format!("empty original {prefix} oracle")));
    }
    Ok(rows)
}
impl<I: Instruments> ReplayCase<I> for SyntaxReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.syntax.root");
    type Prepared = Roots<I>;
    type Expected = RootRows;
    type Output<'a>
        = Vec<(&'a QuerySourceId, Result<WrittenProgram, SyntaxError>)>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: Roots {
                parser: RyoQlSyntaxService::new(check::grammar(kit.clone()), kit),
                requests: fixtures::documents(capture)?,
            },
            expected: (expected(capture, "ROOT\t")?, expected(capture, "STEP\t")?),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .requests
            .iter()
            .map(|doc| {
                (
                    ryo_ql_syntax::root_id(&doc.text),
                    state.parser.read_root(&doc.text),
                )
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut roots = vec![];
        let mut steps = vec![];
        for (id, result) in actual {
            match result {
                Ok(program) => {
                    record_root(id, &program, &mut roots, &mut steps);
                }
                Err(error) => roots.push(format!("{id}: {error}")),
            }
        }
        check::matches_rows(checks, "parsed-roots", &expected.0, &roots);
        check::matches_rows(checks, "step-names-and-source-offsets", &expected.1, &steps);
    }
}

/// Render all root and step fields compared with the original parser observations.
pub(crate) fn record_root(
    id: &QuerySourceId,
    program: &WrittenProgram,
    roots: &mut Vec<String>,
    steps: &mut Vec<String>,
) {
    roots.push(format!(
        "ROOT\t{id}\t{}\t{}\t{}\t{}\t{}",
        program.steps.len(),
        program.imports.len(),
        program.parameters.len(),
        program.observations.len(),
        program.emit.step.0
    ));
    steps.extend(program.steps.iter().map(|step| {
        format!(
            "STEP\t{id}\t{}\t{}\t{}",
            step.name.0,
            usize::from(step.span.start),
            usize::from(step.span.end)
        )
    }));
}

/// Measure the public syntax read operation per original input.
pub(crate) fn syntax_read(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures::fixtures()?;
    let service = check::syntax();
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer =
                hint::black_box(service.read(hint::black_box(ryo_ql_syntax::root(&doc.text))));
        }
    });
    Ok(())
}

/// Measure the public syntax root operation per original input.
pub(crate) fn syntax_root(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures::fixtures()?;
    let service = check::syntax();
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = hint::black_box(service.read_root(hint::black_box(&doc.text)));
        }
    });
    Ok(())
}

/// Measure the public syntax fragment operation per original input.
pub(crate) fn syntax_fragment(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures::fixtures()?;
    let service = check::syntax();
    let first = docs
        .first()
        .ok_or_else(|| ReplayError::new("missing LOG009"))?;
    let inputs = ryo_ql_syntax::sources(ryo_ql_syntax::modules(&first.text)).collect::<Vec<_>>();
    assert_eq!(
        inputs.len(),
        usize::from(BASE_INPUTS),
        "all twelve originally captured fragments must be present"
    );
    bencher.bench_local(|| {
        for doc in inputs.iter().cycle().take(usize::from(size)) {
            let _answer = hint::black_box(
                service.read_fragment(hint::black_box(doc.name), hint::black_box(doc.text)),
            );
        }
    });
    Ok(())
}

/// Measure the public syntax bundle operation per original input.
pub(crate) fn syntax_bundle(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures::fixtures()?;
    let service = check::syntax();
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = hint::black_box(service.read_bundle(hint::black_box(&doc.text)));
        }
    });
    Ok(())
}

/// A primary source document admitted before invoking the reader.
pub(crate) struct ReadInput<I: Instruments> {
    /// Caller-selected reader.
    parser: RyoQlSyntaxService<Environment<I>>,
    /// Borrow the written bytes directly from the restored request.
    request: QueryRequest,
}

/// Measure one complete parse of the first captured root.
pub(crate) struct ReadReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ReadReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.syntax.read");
    type Prepared = ReadInput<I>;
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    type Expected = RootRows;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let Preparation {
            prepared: request,
            expected,
        } = primary(capture)?;
        Ok(Preparation {
            prepared: ReadInput {
                parser: RyoQlSyntaxService::new(check::grammar(kit.clone()), kit),
                request,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let doc = &state.request.text;
        (
            ryo_ql_syntax::root_id(doc),
            state.parser.read(ryo_ql_syntax::root(doc)),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        SyntaxReplay::<I>::verify(expected, vec![actual], checks);
    }
}

/// Restore the one-step call document and its independently recorded written arguments.
pub(crate) fn written_call(
    capture: &Capture,
    kit: ComponentKit,
) -> Result<Preparation<ReadInput<ComponentKit>, Vec<String>>, ReplayError> {
    let expected: Vec<_> = fixtures::text(capture, "front.capture")?
        .lines()
        .filter(|line| line.starts_with("written-call\t"))
        .map(str::to_owned)
        .collect();
    if expected.len() != 1 {
        return Err(ReplayError::new("expected one written call"));
    }
    Ok(Preparation {
        prepared: ReadInput {
            parser: RyoQlSyntaxService::new(check::grammar(kit.clone()), kit),
            request: fixtures::invocation(capture)?,
        },
        expected,
    })
}

/// Root and ordered step rows from the independent capture.
type RootRows = (Vec<String>, Vec<String>);

/// Restore the same primary root and independent oracle for both reader layers.
pub(crate) fn primary(
    capture: &Capture,
) -> Result<Preparation<QueryRequest, RootRows>, ReplayError> {
    let request = fixtures::documents(capture)?
        .into_iter()
        .next()
        .ok_or_else(|| ReplayError::new("missing primary root"))?;
    let id = ryo_ql_syntax::root_id(&request.text);
    let roots = expected(capture, &format!("ROOT\t{id}\t"))?;
    let steps = expected(capture, &format!("STEP\t{id}\t"))?;
    Ok(Preparation {
        prepared: request,
        expected: (roots, steps),
    })
}
