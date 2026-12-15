//! Exercise the two original public typecheck scenarios through the real front checker.

use cucumber::World;
use cucumber::event::ScenarioFinished;
use cucumber::feature::Ext;
use cucumber::gherkin::{Feature, GherkinEnv};
use cucumber::writer::Stats;
use std::io::{Result as IoResult, Write as _};
use std::path::{Path, PathBuf};
mod check;

/// State of one public typecheck scenario.
#[derive(Debug, Default, World)]
struct Behavior {
    /// Query supplied by the original scenario.
    source: String,
    /// Answer observed through the public front.
    answer: String,
}

/// Discover every feature under the package's tests directory without following directory symlinks.
fn features() -> IoResult<Vec<PathBuf>> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut directories = vec![tests];
    let mut features = Vec::new();
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                directories.push(path);
                continue;
            }
            if path.extension().is_some_and(|ext| ext == "feature") && entry.metadata()?.is_file() {
                features.push(path);
            }
        }
    }
    features.sort();
    Ok(features)
}

/// Fails unless every feature parses, every scenario and outline carries exactly one case word,
/// and the features state a success and a refusal.
fn check(features: &[PathBuf]) -> Vec<usize> {
    assert!(!features.is_empty(), "no acceptance features discovered");
    let parsed = features
        .iter()
        .map(|feature| Feature::parse_path(feature, GherkinEnv::default()).map_err(Box::new))
        .collect::<Result<Vec<_>, _>>();
    assert!(parsed.is_ok(), "every feature parses");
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
    assert!(
        scenarios.iter().all(|scenario| !scenario.steps.is_empty()),
        "every scenario has executable steps"
    );
    assert!(
        scenarios.iter().all(|scenario| {
            (!matches!(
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
    assert!(
        one_word_each,
        "every scenario and outline carries exactly one of @succeeds, @refuses, @fails, @rejects"
    );
    for word in ["succeeds", "refuses"] {
        let stated = scenarios
            .iter()
            .any(|scenario| scenario.tags.iter().any(|tag| tag == word));
        assert!(stated, "the features have a @{word} scenario");
    }
    parsed
        .iter()
        .flatten()
        .map(|source| {
            let expanded = Ext::expand_examples(source.clone());
            assert!(expanded.is_ok(), "every outline expands");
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
                    assert!(direct + rules > 0, "every feature has executable scenarios");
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
        .after(|_, _, scenario, finished, _| {
            Box::pin(async move {
                if matches!(finished, ScenarioFinished::StepPassed) {
                    let recorded =
                        writeln!(std::io::stdout().lock(), "OP_SCENARIO\t{}", scenario.name);
                    assert!(recorded.is_ok(), "write complete scenario receipt");
                }
            })
        })
        .fail_on_skipped()
        .run(feature)
        .await;
    let failed = Stats::<Behavior>::execution_has_failed(&result);
    let some_passed = Stats::<Behavior>::passed_steps(&result) != 0;
    assert!(!failed, "a step failed or was skipped");
    assert!(some_passed, "no step passed");
    assert_eq!(
        Stats::<Behavior>::passed_steps(&result),
        expected_steps,
        "every discovered scenario and example must execute"
    );
}

#[::tokio::main(flavor = "current_thread")]
async fn main() -> IoResult<()> {
    let features = features()?;
    let expected = check(&features);
    for (feature, expected_steps) in features.into_iter().zip(expected) {
        run(feature, expected_steps).await;
    }
    Ok(())
}
