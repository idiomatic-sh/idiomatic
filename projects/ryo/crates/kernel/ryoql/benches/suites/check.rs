//! Reproduce build 139's admitted source documents and independent success or refusal.
use crate::fixtures::{documents, fixtures, text};
use instrumentation::{Instruments, Off};
use ryo_operators::{OperatorCatalog as _, operator_catalog::service::OperatorCatalogService};
use ryo_relations::CatalogService;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::Syntax as _;
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::ryo_ql_syntax::service::modules;
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, QuerySummary, RyoQlSyntaxEnv,
    RyoQlSyntaxService,
};
use std::hint::black_box;
use std::marker::PhantomData;

/// Concrete service types selected for this measured workload.
pub(crate) struct Environment<I>(PhantomData<I>);
impl<I: Instruments> RyoQlSyntaxEnv for Environment<I> {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = I;
}
impl<I: Instruments> CheckEnv for Environment<I> {
    type Syntax = RyoQlSyntaxService<Self>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}
/// Construct the real checker over the supplied recorder.
pub(crate) fn checker<I>(kit: I) -> CheckService<Environment<I>>
where
    I: Instruments,
{
    CheckService::new(
        RyoQlSyntaxService::new(grammar(kit.clone()), kit.clone()),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone()),
        ryo_ryoql::ConditionSitesService::new(kit.clone()),
        ryo_ryoql::ObservationInputsService::new(kit.clone()),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}
/// Render first-use order with the same names used in the original observations.
fn summary_rows(
    id: &ryo_ryoql::QuerySourceId,
    summary: &QuerySummary,
    operators: &OperatorCatalogService<Off>,
) -> [String; 2] {
    [
        format!(
            "RELATIONS\t{id}\t{}",
            summary
                .relations
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",")
        ),
        format!(
            "OPERATORS\t{id}\t{}",
            summary
                .operators
                .iter()
                .map(|&name| <&str>::from(operators.word(name)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    ]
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
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<Answer, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let requests = documents(capture)?;
        if u64::try_from(requests.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new("input root count differs from capture"));
        }
        // The archive ends with a separate parser rejection. Validate it before
        // timing, then give the checker only its own independently captured rows.
        let mut rows = text(capture, "expected.capture")?.lines();
        // The frozen client embeds the rejection input, separate from the timed queries.
        let truncated = include_str!("../archive/sources/admission.rs.in")
            .split_once(r#".read(QueryView(""#)
            .and_then(|(_, tail)| tail.split_once(r#""))"#))
            .map(|(query, _)| query)
            .ok_or_else(|| ReplayError::new("missing archived truncated step"))?;
        let refusal = syntax()
            .read(truncated.into())
            .err()
            .ok_or_else(|| ReplayError::new("parser accepted the archived truncated step"))?;
        let expected_refusal = format!("REFUSAL\ttruncated-step\t{refusal}");
        if rows.next_back() != Some(expected_refusal.as_str()) {
            return Err(ReplayError::new("archived syntax refusal differs"));
        }
        Ok(Preparation {
            prepared: Input {
                checker: checker(kit),
                requests,
            },
            expected: rows.map(str::to_owned).collect(),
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
        let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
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
                    for (name, fragment) in checked.modules.as_ref() {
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
                    result.extend(summary_rows(id, &answer.summary, &operators));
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
                .iter()
                .map(String::as_str)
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
    let expected = phase_rows(capture, label)?;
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
pub(crate) fn check(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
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
pub(crate) fn check_parsed(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures()?;
    let checker = checker(Off);
    let parser = ryo_ryoql::factory::new(syntax(), Off);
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
pub(crate) fn check_locate(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let checker = checker(Off);
    let docs = fixtures()?
        .into_iter()
        .map(|doc| checker.check(doc))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _observed = black_box(checker.locate(black_box(doc), black_box("comment".into())));
        }
    });
    Ok(())
}

/// Measure the public check summary operation per original input.
pub(crate) fn check_summary(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let checker = checker(Off);
    let docs = fixtures()?
        .into_iter()
        .map(|doc| checker.check(doc))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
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
pub(crate) fn syntax() -> RyoQlSyntaxService<Environment<Off>> {
    RyoQlSyntaxService::new(grammar(Off), Off)
}

/// Checked primary query and checker with an isolated summary clock.
pub(crate) struct SummaryInput {
    /// The checker selected at composition.
    checker: CheckService<Environment<ryo_replay::ComponentKit>>,
    /// Linked before measuring first-use collection.
    query: CheckedQuery,
}

/// Price relation and operator first-use collection on an already linked document.
pub(crate) struct SummaryReplay;
impl ReplayCase<ryo_replay::RecordingKit> for SummaryReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.summary");
    type Prepared = SummaryInput;
    type Output<'a> = (&'a ryo_ryoql::QuerySourceId, QuerySummary);
    type Expected = [String; 2];
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let checker = checker(kit.at_point("ryoql.check.summary"));
        let request = documents(capture)?
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let query = checker
            .check(request)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let original = text(capture, "expected.capture")?;
        let first = |prefix: &str| {
            original
                .lines()
                .find(|line| line.starts_with(prefix))
                .map(str::to_owned)
                .ok_or_else(|| ReplayError::new(format!("missing primary {prefix} row")))
        };
        Ok(Preparation {
            prepared: SummaryInput { checker, query },
            expected: [first("RELATIONS\t")?, first("OPERATORS\t")?],
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (&state.query.source, state.checker.summary(&state.query))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let rows = summary_rows(
            actual.0,
            &actual.1,
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        );
        for ((label, wanted), found) in ["relation-summary", "operator-summary"]
            .into_iter()
            .zip(expected)
            .zip(&rows)
        {
            matches_rows(
                checks,
                label,
                std::slice::from_ref(wanted),
                std::slice::from_ref(found),
            );
        }
    }
}

/// Prepare a single linked request with the independently captured rows for its source.
pub(crate) fn primary(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
    label: &str,
) -> Result<Preparation<Input<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    let mut data = restore(capture, kit, label)?;
    data.prepared.requests.truncate(1);
    let request = data
        .prepared
        .requests
        .first()
        .ok_or_else(|| ReplayError::new("missing primary query"))?;
    let id = ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text).to_string();
    data.expected
        .retain(|row| row.split('\t').nth(1) == Some(id.as_str()));
    if data.expected.is_empty() {
        return Err(ReplayError::new(format!("missing {label} rows for {id}")));
    }
    Ok(data)
}

/// Prepare exactly one fragment invocation with recorded answers for the selected phase.
pub(crate) fn invocation(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
    label: &str,
) -> Result<Preparation<Input<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    let expected = phase_rows(capture, label)?;
    Ok(Preparation {
        prepared: Input {
            checker: checker(kit),
            requests: vec![crate::fixtures::invocation(capture)?],
        },
        expected,
    })
}

/// Read nonempty phase observations from the original capture.
fn phase_rows(capture: &Capture, label: &str) -> Result<Vec<String>, ReplayError> {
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
    Ok(expected)
}

/// Bind every grammar stage to the recorder used by this fixture.
pub(crate) fn grammar<I>(kit: I) -> <Environment<I> as RyoQlSyntaxEnv>::Documents
where
    I: Instruments,
{
    ryo_ryoql::ProgramTextService::new(
        ryo_ryoql::ProgramLineService::new(
            ryo_ryoql::QuerySyntaxService::new(
                ryo_ryoql::QueryTokensService::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::QueryTokensService::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::ProgramIdentityService::new(kit.clone()),
        kit,
    )
}
