//! Replay the two original root programs at their reader boundary.
use super::check::BASE_INPUTS;
use super::check::Environment;
use super::check::{matches_rows, syntax};
use crate::fixtures::fixtures;
use crate::fixtures::{documents, text};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::{modules, root, sources};
use ryo_ryoql::{
    QueryRequest, Syntax as _, SyntaxService, WrittenProgram, syntax::service::root_id,
};
use std::hint::black_box;
use std::marker::PhantomData;

/// Root-reader workload for the two observed documents.
pub(crate) struct SyntaxReplay<I>(PhantomData<I>);
/// Prepared root documents and their reader.
pub(crate) struct Roots<I: Instruments> {
    /// Parser retained by this workload.
    parser: SyntaxService<Environment<I>>,
    /// Original queries in capture order.
    requests: Vec<QueryRequest>,
}
/// Read nonempty observation rows for a named type of original result.
pub(crate) fn expected(capture: &Capture, prefix: &str) -> Result<Vec<String>, ReplayError> {
    let rows: Vec<_> = text(capture, "expected.capture")?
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
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a>
        = Vec<(
        &'a ryo_ryoql::QuerySourceId,
        Result<WrittenProgram, ryo_ryoql::SyntaxError>,
    )>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: Roots {
                parser: SyntaxService::new(kit),
                requests: documents(capture)?,
            },
            expected: (expected(capture, "ROOT\t")?, expected(capture, "STEP\t")?),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .requests
            .iter()
            .map(|doc| (root_id(&doc.text), state.parser.read_root(&doc.text)))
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
                Err(error) => roots.push(format!("{id}: {error}")),
            }
        }
        matches_rows(checks, "parsed-roots", &expected.0, &roots);
        matches_rows(checks, "step-names-and-source-offsets", &expected.1, &steps);
    }
}

/// Measure the public syntax read operation per original input.
pub(crate) fn syntax_read(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let service = syntax();
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = black_box(service.read(black_box(root(&doc.text))));
        }
    });
    Ok(())
}

/// Measure the public syntax root operation per original input.
pub(crate) fn syntax_root(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let service = syntax();
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = black_box(service.read_root(black_box(&doc.text)));
        }
    });
    Ok(())
}

/// Measure the public syntax fragment operation per original input.
pub(crate) fn syntax_fragment(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let service = syntax();
    let first = docs.first().ok_or("missing LOG009")?;
    let inputs = sources(modules(&first.text)).collect::<Vec<_>>();
    assert_eq!(
        inputs.len(),
        usize::from(BASE_INPUTS),
        "all twelve originally captured fragments must be present"
    );
    bencher.bench_local(|| {
        for doc in inputs.iter().cycle().take(usize::from(size)) {
            let _answer =
                black_box(service.read_fragment(black_box(doc.name), black_box(doc.text)));
        }
    });
    Ok(())
}

/// Measure the public syntax bundle operation per original input.
pub(crate) fn syntax_bundle(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let service = syntax();
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = black_box(service.read_bundle(black_box(&doc.text)));
        }
    });
    Ok(())
}
