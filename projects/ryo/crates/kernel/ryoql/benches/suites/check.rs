//! Reproduce build 139's admitted source documents and independent success or refusal.
use crate::fixtures::{documents, fixtures, text};
use instrumentation::{Instruments, Off};
use ryo_operators::{OperatorCatalog as _, operator_catalog::service::OperatorCatalogService};
use ryo_relations::CatalogService;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::modules;
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, QuerySummary, SyntaxEnv,
    SyntaxService,
};
use ryo_ryoql::{Parse as _, ParseService};
use std::hint::black_box;
use std::marker::PhantomData;

/// Concrete service types selected for this measured workload.
pub(crate) struct Environment<I>(PhantomData<I>);
impl<I: Instruments> SyntaxEnv for Environment<I> {
    type Instruments = I;
}
impl<I: Instruments> CheckEnv for Environment<I> {
    type Syntax = SyntaxService<Self>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}
/// Construct the real checker over the supplied recorder.
pub(crate) fn checker<I>(kit: I) -> CheckService<Environment<I>>
where
    I: Instruments,
{
    CheckService::new(
        SyntaxService::new(kit.clone()),
        CatalogService,
        OperatorCatalogService::new(kit.clone()),
        kit,
    )
}
/// Workload measuring complete front admission.
pub(crate) struct CheckReplay<I>(PhantomData<I>);
/// Bound checker and the original requests.
pub(crate) struct Input<I: Instruments> {
    /// Checker with all collaborators bound before timing.
    pub checker: CheckService<Environment<I>>,
    /// Original queries in capture order.
    pub requests: Vec<QueryRequest>,
}
/// Checked source and the caller-visible summary.
pub(crate) struct Answer {
    /// Accepted, linked query.
    checked: CheckedQuery,
    /// Public first-use relations and operators.
    summary: QuerySummary,
}
impl<I: Instruments> ReplayCase<I> for CheckReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.check");
    type Prepared = Input<I>;
    type Expected = String;
    type Output<'a> = Vec<Result<Answer, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let requests = documents(capture)?;
        if u64::try_from(requests.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new("input root count differs from capture"));
        }
        Ok(Preparation {
            prepared: Input {
                checker: checker(kit),
                requests,
            },
            expected: text(capture, "expected.capture")?.to_owned(),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        std::mem::take(&mut state.requests)
            .into_iter()
            .map(|request| {
                state.checker.check(request).map(|checked| {
                    let summary = state.checker.summary(&checked);
                    Answer { checked, summary }
                })
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut result = Vec::new();
        let operators = OperatorCatalogService::new(Off);
        for answer in actual {
            match answer {
                Ok(answer) => {
                    let checked = &answer.checked;
                    let id = &checked.source;
                    let program = &checked.root;
                    result.push(format!(
                        "ROOT\t{id}\t{}\t{}\t{}\t{}\t{}",
                        program.steps.len(),
                        program.imports.len(),
                        program.parameters.len(),
                        program.observations.len(),
                        program.emit.step.0
                    ));
                    for step in &program.steps {
                        result.push(format!(
                            "STEP\t{id}\t{}\t{}\t{}",
                            step.name.0,
                            usize::from(step.span.start),
                            usize::from(step.span.end)
                        ));
                    }
                    for (name, fragment) in ryo_ryoql::parse::service::fragments(&checked.modules) {
                        result.push(format!(
                            "FRAGMENT\t{name}\t{}\t{}\t{}\t{}\t{}",
                            fragment.imports.len(),
                            fragment.inputs.len(),
                            fragment.parameters.len(),
                            fragment.steps.len(),
                            fragment.result.step.0
                        ));
                    }
                    result.push(format!("FRONT\t{id}\taccepted"));
                    result.push(format!(
                        "RELATIONS\t{id}\t{}",
                        answer
                            .summary
                            .relations
                            .iter()
                            .map(AsRef::as_ref)
                            .collect::<Vec<_>>()
                            .join(",")
                    ));
                    result.push(format!(
                        "OPERATORS\t{id}\t{}",
                        answer
                            .summary
                            .operators
                            .iter()
                            .map(|&name| <&str>::from(operators.word(name)))
                            .collect::<Vec<_>>()
                            .join(",")
                    ));
                }
                Err(error) => result.push(format!("FRONT\trefused\t{error}")),
            }
        }
        for (prefix, name) in [
            ("ROOT\t", "parsed-roots"),
            ("STEP\t", "step-names-and-source-offsets"),
            ("FRAGMENT\t", "all-imported-signatures"),
            ("FRONT\t", "checked-admission"),
            ("RELATIONS\t", "relation-summary"),
            ("OPERATORS\t", "operator-summary"),
        ] {
            let wanted = expected
                .lines()
                .filter(|line| line.starts_with(prefix))
                .collect::<Vec<_>>();
            let got = result
                .iter()
                .map(String::as_str)
                .filter(|line| line.starts_with(prefix))
                .collect::<Vec<_>>();
            checks.check(
                name,
                if !wanted.is_empty() && got == wanted {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {wanted:?}, observed {got:?}"
                    )))
                },
            );
        }
    }
}

/// Restore authentic query bytes, the original language schema and a selected phase oracle.
pub(crate) fn restore<I>(
    capture: &Capture,
    kit: I,
    label: &str,
) -> Result<Preparation<Input<I>, Vec<String>>, ReplayError>
where
    I: Instruments,
{
    let expected = text(capture, "front.capture")?
        .lines()
        .filter(|line| line.split_once('\t').is_some_and(|(name, _)| name == label))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if expected.is_empty() {
        return Err(ReplayError::new(format!(
            "missing original observation for {label}"
        )));
    }
    Ok(Preparation {
        prepared: Input {
            checker: checker(kit),
            requests: documents(capture)?,
        },
        expected,
    })
}
/// Measure the public checker, leaving projections of the returned trees outside the interval.
pub(crate) fn checked<I>(state: &mut Input<I>) -> Vec<Result<CheckedQuery, ryo_ryoql::CheckError>>
where
    I: Instruments,
{
    std::mem::take(&mut state.requests)
        .into_iter()
        .map(|request| state.checker.check(request))
        .collect()
}
/// Verify every restored document, recording an unexpected refusal in the same logical requirement.
pub(crate) fn compare(
    expected: &[String],
    actual: Vec<Result<CheckedQuery, ryo_ryoql::CheckError>>,
    checks: &mut OracleChecks,
    name: &str,
    project: impl Fn(&CheckedQuery, &mut Vec<String>),
) {
    let mut rows = Vec::new();
    for result in actual {
        match result {
            Ok(query) => project(&query, &mut rows),
            Err(error) => rows.push(error.to_string()),
        }
    }
    matches_rows(checks, name, expected, &rows);
}
/// Compare an ordered sequence with its independently recorded counterpart.
pub(crate) fn matches_rows(
    checks: &mut OracleChecks,
    name: &str,
    wanted: &[String],
    found: &[String],
) {
    checks.check(
        name,
        if wanted == found {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "expected {wanted:?}, observed {found:?}"
            )))
        },
    );
}

/// Measure the public check operation per original input.
pub(crate) fn check(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let checker = checker(Off);
    bencher
        .with_inputs(|| {
            docs.iter()
                .cycle()
                .take(usize::from(size))
                .cloned()
                .collect::<Vec<_>>()
        })
        .bench_local_values(|batch| {
            for doc in batch {
                let _answer = black_box(checker.check(black_box(doc)));
            }
        });
    Ok(())
}

/// Measure the public check parsed operation per original input.
pub(crate) fn check_parsed(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let checker = checker(Off);
    let parser = ParseService::new(syntax(), Off);
    let parsed = docs
        .iter()
        .map(|doc| {
            parser
                .modules(modules(&doc.text))
                .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    bencher
        .with_inputs(|| {
            docs.iter()
                .cycle()
                .take(usize::from(size))
                .cloned()
                .collect::<Vec<_>>()
        })
        .bench_local_values(|batch| {
            for (doc, modules) in batch.into_iter().zip(parsed.iter().cycle()) {
                let _answer = black_box(checker.check_parsed(black_box(doc), black_box(modules)));
            }
        });
    Ok(())
}

/// Measure the public check locate operation per original input.
pub(crate) fn check_locate(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let checker = checker(Off);
    let docs = fixtures()?
        .into_iter()
        .map(|doc| checker.check(doc))
        .collect::<Result<Vec<_>, _>>()?;
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _observed = black_box(checker.locate(black_box(doc), black_box("comment".into())));
        }
    });
    Ok(())
}

/// Measure the public check summary operation per original input.
pub(crate) fn check_summary(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let checker = checker(Off);
    let docs = fixtures()?
        .into_iter()
        .map(|doc| checker.check(doc))
        .collect::<Result<Vec<_>, _>>()?;
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _observed = black_box(checker.summary(black_box(doc)));
        }
    });
    Ok(())
}

/// One complete pass over the imported fragment population; paired roots repeat equally.
pub(crate) const BASE_INPUTS: u16 = 12;
/// Compose the product parser with the zero-observation adapter.
pub(crate) fn syntax() -> SyntaxService<Environment<Off>> {
    SyntaxService::new(Off)
}
