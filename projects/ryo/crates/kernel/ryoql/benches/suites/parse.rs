//! Replay both captured module catalogs and compare every original fragment signature.
use super::{check, ryo_ql_syntax};
use crate::fixtures;
use divan::Bencher;
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax_service;
use ryo_ryoql::{
    ParsedModules, QueryRequest, QuerySourceId, RuleProgram, RuleText, UnreadFragment,
};
use std::hint;

/// Module-admission workload over the original named catalogs.
pub(crate) struct ParseReplay;
/// Prepared parser and source bundles.
pub(crate) struct Catalogs<P> {
    /// Parser retained by this workload.
    parser: P,
    /// Original queries in capture order.
    requests: Vec<QueryRequest>,
}
impl<P: ParseServicePort + 'static> ReplayCase<RecordingKit, P> for ParseReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.parse.modules");
    type Prepared = Catalogs<P>;
    type Expected = Vec<String>;
    type Output<'a>
        = Vec<Result<ParsedModules, UnreadFragment>>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: Catalogs {
                parser: kit,
                requests: fixtures::documents(capture)?,
            },
            expected: ryo_ql_syntax::expected(capture, "FRAGMENT\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .requests
            .iter()
            .map(|request| {
                state
                    .parser
                    .modules(ryo_ql_syntax_service::modules(&request.text))
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut rows = Vec::new();
        for result in actual {
            match result {
                Ok(catalog) => rows.extend(catalog.as_ref().iter().map(|(name, fragment)| {
                    format!(
                        "FRAGMENT\t{name}\t{}\t{}\t{}\t{}\t{}",
                        fragment.imports.len(),
                        fragment.inputs.len(),
                        fragment.parameters.len(),
                        fragment.steps.len(),
                        fragment.result.step.0
                    )
                })),
                Err(error) => rows.push(error.to_string()),
            }
        }
        check::matches_rows(checks, "all-imported-signatures", expected, &rows);
    }
}

/// Measure the public parse modules operation per original input.
pub(crate) fn parse_modules(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures::fixtures()?;
    let parser = ryo_ryoql::factory::new(check::syntax(), Off);
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = hint::black_box(
                parser.modules(hint::black_box(ryo_ql_syntax_service::modules(&doc.text))),
            );
        }
    });
    Ok(())
}

/// Measure the public parse rules operation per original input.
pub(crate) fn parse_rules(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let docs = fixtures::fixtures()?;
    let parser = ryo_ryoql::factory::new(check::syntax(), Off);
    let rules = docs
        .iter()
        .map(|doc| {
            RuleText::Written(
                <&str>::from(ryo_ql_syntax_service::root(&doc.text))
                    .to_owned()
                    .into(),
            )
        })
        .collect::<Vec<_>>();
    let batch = rules
        .iter()
        .cycle()
        .take(usize::from(size))
        .collect::<Vec<_>>();
    bencher.bench_local(|| hint::black_box(parser.rules(hint::black_box(&batch))));
    Ok(())
}

/// A pair of rule texts in capture order and the reader that will admit them.
pub(crate) struct RulesInput<P> {
    /// Production batch admission.
    parser: P,
    /// Root source identities from the restored requests.
    ids: [QuerySourceId; 2],
    /// Owned texts backing the borrowed batch.
    rules: [RuleText; 2],
}

/// Time one batch parse and check both programs against their written declarations.
pub(crate) struct RulesReplay;
impl<P: ParseServicePort + 'static> ReplayCase<RecordingKit, P> for RulesReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.parse.rules");
    type Prepared = RulesInput<P>;
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a>
        = (&'a [QuerySourceId; 2], Vec<RuleProgram>)
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let pair: [QueryRequest; 2] =
            fixtures::documents(capture)?
                .try_into()
                .map_err(|docs: Vec<QueryRequest>| {
                    ReplayError::new(format!("expected two rule texts, got {}", docs.len()))
                })?;
        let ids = pair
            .each_ref()
            .map(|request| ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text).clone());
        let rules = pair.each_ref().map(|request| {
            RuleText::Written(
                <&str>::from(ryo_ql_syntax_service::root(&request.text))
                    .to_owned()
                    .into(),
            )
        });
        Ok(Preparation {
            prepared: RulesInput {
                parser: kit,
                ids,
                rules,
            },
            expected: (
                ryo_ql_syntax::expected(capture, "ROOT\t")?,
                ryo_ql_syntax::expected(capture, "STEP\t")?,
            ),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (&state.ids, state.parser.rules(&state.rules.each_ref()))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (ids, results) = actual;
        let mut roots = Vec::new();
        let mut steps = Vec::new();
        if results.len() != ids.len() {
            roots.push(format!("unexpected batch size: {}", results.len()));
        }
        for (id, result) in ids.iter().zip(results) {
            match result {
                RuleProgram::Parsed(parsed) => {
                    ryo_ql_syntax::record_root(id, parsed.as_ref(), &mut roots, &mut steps);
                }
                RuleProgram::Unread(error) => {
                    roots.push(format!("{id}: {}", error.as_ref()));
                }
            }
        }
        check::matches_rows(checks, "parsed-roots", &expected.0, &roots);
        check::matches_rows(checks, "step-names-and-source-offsets", &expected.1, &steps);
    }
}
