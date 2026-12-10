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
    Parse as _, ParseService, ParsedModules, QueryRequest, SyntaxService, UnreadFragment,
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
    parser: ParseService<SyntaxService<Environment<I>>, I>,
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
                parser: ParseService::new(SyntaxService::new(kit.clone()), kit),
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
