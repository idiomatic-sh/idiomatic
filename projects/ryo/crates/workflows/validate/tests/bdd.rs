//! Acceptance runner for `ryo_validate` features.

use ::cargo_metadata::{Error as MetadataError, MetadataCommand};
use ::cucumber::World;
use ::cucumber::feature::Ext;
use ::cucumber::gherkin::{Feature, GherkinEnv};
use ::cucumber::writer::Stats;
use ::std::path::PathBuf;
use ryo_plan::lower::errors::PlanError;
use ryo_relations::description::types::{KindVocabularies, KindVocabulary};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{BoundObservationInput, CheckedQuery};
use ryo_ryoql::query_tokens::types::{Attribution, QuerySpan};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
#[path = "support/language/fake.rs"]
mod language_fake;
#[path = "support/runtime/factory.rs"]
mod runtime_factory;
#[path = "../src/inbound/use_cases/validate/acceptance.rs"]
mod validate;

/// Cucumber world holding scenario inputs, call log, and observed verdicts.
#[derive(Debug, Default, World)]
struct Behavior {
    /// Custom root query text for scenarios that vary query structure.
    query: Option<&'static str>,
    /// Root text byte length for the active query.
    root_len: Option<usize>,
    /// Whether this scenario should judge with the real `LowerService` (e.g. multi-fault ordering).
    use_real_judge: bool,
    /// Whether `locate` should delegate to real `CheckService::locate` instead of a fixed origin.
    use_real_locate: bool,
    /// Scripted check error, if any.
    check_error: Option<CheckError>,
    /// Scripted judge error, if any.
    judge_error: Option<PlanError>,
    /// Scripted judge step count on success.
    judge_steps: Option<u64>,
    /// Scripted attribution returned by `locate`.
    locate_origin: Option<Attribution>,
    /// Expected `ValidateError::UnknownKind` span for the active scenario.
    expected_unknown_span: Option<QuerySpan>,
    /// Scripted language kind vocabularies.
    kinds: Vec<KindVocabulary>,
    /// Bound observations supplied on the request.
    observations: Vec<BoundObservationInput>,
    /// Checked query handed from check to judge.
    checked: Option<CheckedQuery>,
    /// Observed `(CheckedQuery, KindVocabularies)` pairs handed to judge.
    observed_judge: Vec<(CheckedQuery, KindVocabularies)>,
    /// Recorded cross-port call order.
    log: Vec<&'static str>,
    /// Captured use-case verdict.
    verdict: Option<Result<ValidateReport, ValidateError>>,
}

/// The colocated acceptance features of this crate, sorted.
fn features() -> Result<Vec<PathBuf>, MetadataError> {
    let tests = MetadataCommand::new()
        .manifest_path(::std::concat!(
            ::std::env!("CARGO_MANIFEST_DIR"),
            "/Cargo.toml"
        ))
        .no_deps()
        .other_options(::std::vec!["--offline".into(), "--locked".into()])
        .exec()?
        .workspace_root
        .join(::std::file!())
        .with_file_name("");
    let inbound = tests.with_file_name("src").join("inbound");
    let mut features = Vec::new();
    for namespace in ["use_cases", "contracts"] {
        let owners = inbound.join(namespace);
        if !owners.is_dir() {
            continue;
        }
        for owner in std::fs::read_dir(owners)? {
            let owner = owner?.path();
            if owner.is_dir() {
                features.push(owner.join("acceptance.feature"));
            }
        }
    }
    features.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "feature")
    });
    features.sort();
    Ok(features)
}

/// Fails unless every feature parses, every scenario and outline carries exactly one case word,
/// and the features state a success and a refusal.
fn check(features: &[PathBuf]) -> Vec<usize> {
    ::std::assert!(!features.is_empty(), "no acceptance features discovered");
    let parsed = features
        .iter()
        .map(|feature| Feature::parse_path(feature, GherkinEnv::default()).map_err(Box::new))
        .collect::<Result<Vec<_>, _>>();
    ::std::assert!(parsed.is_ok(), "every feature parses");
    let scenarios = parsed
        .iter()
        .flatten()
        .flat_map(|feature| {
            feature
                .scenarios
                .iter()
                .chain(feature.rules.iter().flat_map(|rule| rule.scenarios.iter()))
        })
        .collect::<Vec<_>>();
    ::std::assert!(
        scenarios.iter().all(|scenario| !scenario.steps.is_empty()),
        "every scenario has executable steps"
    );
    ::std::assert!(
        scenarios.iter().all(|scenario| {
            (!::std::matches!(
                scenario.keyword.as_str(),
                "Scenario Outline" | "Scenario Template"
            ) || !scenario.examples.is_empty())
                && scenario.examples.iter().all(|examples| {
                    examples
                        .table
                        .as_ref()
                        .is_some_and(|table| table.rows.len() > 1)
                })
        }),
        "every outline and Examples table has a data row"
    );
    let words = ["succeeds", "refuses", "fails", "rejects"];
    let one_word_each = scenarios.iter().all(|scenario| {
        scenario
            .tags
            .iter()
            .filter(|tag| words.contains(&tag.as_str()))
            .count()
            == 1
    });
    ::std::assert!(
        one_word_each,
        "every scenario and outline carries exactly one of @succeeds, @refuses, @fails, @rejects"
    );
    for word in ["succeeds", "refuses"] {
        let stated = scenarios
            .iter()
            .any(|scenario| scenario.tags.iter().any(|tag| tag == word));
        ::std::assert!(stated, "the features have a @{word} scenario");
    }
    parsed
        .iter()
        .flatten()
        .map(|source| {
            let expanded = Ext::expand_examples(source.clone());
            ::std::assert!(expanded.is_ok(), "every outline expands");
            expanded
                .iter()
                .map(|feature| {
                    let background = feature
                        .background
                        .as_ref()
                        .map_or(0, |setup| setup.steps.len());
                    let direct: usize = feature
                        .scenarios
                        .iter()
                        .map(|scenario| scenario.steps.len() + background)
                        .sum();
                    let rules: usize = feature
                        .rules
                        .iter()
                        .map(|rule| {
                            let rule_background = background
                                + rule
                                    .background
                                    .as_ref()
                                    .map_or(0, |setup| setup.steps.len());
                            rule.scenarios
                                .iter()
                                .map(|scenario| scenario.steps.len() + rule_background)
                                .sum::<usize>()
                        })
                        .sum();
                    ::std::assert!(direct + rules > 0, "every feature has executable scenarios");
                    direct + rules
                })
                .sum()
        })
        .collect()
}

/// Runs one feature, failing on a skipped step, on a failed step and when no step passed.
async fn run(feature: PathBuf, expected_steps: usize) {
    let result = <Behavior as World>::cucumber()
        .with_default_cli()
        .fail_on_skipped()
        .run(feature)
        .await;
    let failed = Stats::<Behavior>::execution_has_failed(&result);
    let some_passed = Stats::<Behavior>::passed_steps(&result) != 0;
    ::std::assert!(!failed, "a step failed or was skipped");
    ::std::assert!(some_passed, "no step passed");
    ::std::assert_eq!(
        Stats::<Behavior>::passed_steps(&result),
        expected_steps,
        "every discovered scenario and example must execute"
    );
}

#[::tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), MetadataError> {
    let features = features()?;
    let expected = check(&features);
    for (feature, expected_steps) in features.into_iter().zip(expected) {
        run(feature, expected_steps).await;
    }
    Ok(())
}
