//! Replay both captured module catalogs and compare every original fragment signature.
use super::check::Environment;
use super::check::matches_rows;
use super::check::syntax;
use super::syntax::expected;
use crate::fixtures::documents;
use crate::fixtures::fixtures;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{
    DocumentSyntaxService, Parse as _, ParseService, ParsedModules, QueryRequest, UnreadFragment,
    parse::service::fragments, syntax::service::modules,
};
use ryo_ryoql::{RuleText, syntax::service::root};
use std::hint::black_box;
use std::marker::PhantomData;
/// Module-admission workload over the original named catalogs.
pub(crate) struct ParseReplay<I>(PhantomData<I>);
/// Prepared parser and source bundles.
pub(crate) struct Catalogs<I: Instruments> {
    /// Parser retained by this workload.
    parser: ParseService<DocumentSyntaxService<Environment<I>>, I>,
    /// Original queries in capture order.
    requests: Vec<QueryRequest>,
}
impl<I: Instruments> ReplayCase<I> for ParseReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.parse.modules");
    type Prepared = Catalogs<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Vec<Result<ParsedModules, UnreadFragment>>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: Catalogs {
                parser: ParseService::new(
                    DocumentSyntaxService::new(super::check::grammar(kit.clone()), kit.clone()),
                    kit,
                ),
                requests: documents(capture)?,
            },
            expected: expected(capture, "FRAGMENT\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .requests
            .iter()
            .map(|request| state.parser.modules(modules(&request.text)))
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut rows = Vec::new();
        for result in actual {
            match result {
                Ok(catalog) => rows.extend(fragments(&catalog).iter().map(|(name, fragment)| {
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
        matches_rows(checks, "all-imported-signatures", expected, &rows);
    }
}

/// Measure the public parse modules operation per original input.
pub(crate) fn parse_modules(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let parser = ParseService::new(syntax(), Off);
    bencher.bench_local(|| {
        for doc in docs.iter().cycle().take(usize::from(size)) {
            let _answer = black_box(parser.modules(black_box(modules(&doc.text))));
        }
    });
    Ok(())
}

/// Measure the public parse rules operation per original input.
pub(crate) fn parse_rules(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs = fixtures()?;
    let parser = ParseService::new(syntax(), Off);
    let rules = docs
        .iter()
        .map(|doc| RuleText::Written(<&str>::from(root(&doc.text)).to_owned().into()))
        .collect::<Vec<_>>();
    let batch = rules
        .iter()
        .cycle()
        .take(usize::from(size))
        .collect::<Vec<_>>();
    bencher.bench_local(|| black_box(parser.rules(black_box(&batch))));
    Ok(())
}

/// A pair of rule texts in capture order and the reader that will admit them.
pub(crate) struct RulesInput {
    /// Production batch admission.
    parser: ParseService<
        DocumentSyntaxService<Environment<ryo_replay::ComponentKit>>,
        ryo_replay::ComponentKit,
    >,
    /// Root source identities from the restored requests.
    ids: [ryo_ryoql::QuerySourceId; 2],
    /// Owned texts backing the borrowed batch.
    rules: [RuleText; 2],
}

/// Time one batch parse and check both programs against their written declarations.
pub(crate) struct RulesReplay;
impl ReplayCase<ryo_replay::RecordingKit> for RulesReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.parse.rules");
    type Prepared = RulesInput;
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = (
        &'a [ryo_ryoql::QuerySourceId; 2],
        Vec<ryo_ryoql::RuleProgram>,
    );
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let kit = kit.at_point("ryoql.parse.rules");
        let pair: [QueryRequest; 2] =
            documents(capture)?
                .try_into()
                .map_err(|docs: Vec<QueryRequest>| {
                    ReplayError::new(format!("expected two rule texts, got {}", docs.len()))
                })?;
        let ids = pair
            .each_ref()
            .map(|request| ryo_ryoql::syntax::service::root_id(&request.text).clone());
        let rules = pair
            .each_ref()
            .map(|request| RuleText::Written(<&str>::from(root(&request.text)).to_owned().into()));
        Ok(Preparation {
            prepared: RulesInput {
                parser: ParseService::new(
                    DocumentSyntaxService::new(super::check::grammar(kit.clone()), kit.clone()),
                    kit,
                ),
                ids,
                rules,
            },
            expected: (expected(capture, "ROOT\t")?, expected(capture, "STEP\t")?),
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
                ryo_ryoql::RuleProgram::Parsed(parsed) => super::syntax::record_root(
                    id,
                    ryo_ryoql::parse::service::program(&parsed),
                    &mut roots,
                    &mut steps,
                ),
                ryo_ryoql::RuleProgram::Unread(error) => roots.push(format!(
                    "{id}: {}",
                    <&str>::from(ryo_ryoql::parse::service::text(&error))
                )),
            }
        }
        matches_rows(checks, "parsed-roots", &expected.0, &roots);
        matches_rows(checks, "step-names-and-source-offsets", &expected.1, &steps);
    }
}
