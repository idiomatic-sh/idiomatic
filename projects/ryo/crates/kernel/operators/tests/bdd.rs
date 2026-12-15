//! Execute the original plan and worker feature files against the rebuilt services.
#[path = "support/run/builder.rs"]
mod builder;
#[path = "support/tables/fake.rs"]
mod tables;
use cucumber::{given, then, when};
use ryo_symbols::intern::interface::InternServicePort as _;
/// Inputs and results shared by the steps of one scenario.
#[derive(Debug, Default, cucumber::World)]
struct Behavior {
    /// Authored program or worker input.
    input: String,
    /// Result returned by the prepared service or worker.
    result: String,
}
/// Store the feature input for the next step.
#[given(expr = "the plan program {string}")]
#[given(expr = "the run input {string}")]
fn given_input(world: &mut Behavior, input: String) {
    world.input = input;
}
/// Prepare the authored query graph.
#[when("plan runs")]
fn prepare(world: &mut Behavior) {
    world.result = plan(&world.input);
}
/// Execute the worker against the selected fact input.
#[when("run runs")]
fn evaluate(world: &mut Behavior) {
    world.result = observe(&world.input);
}
/// Match the exact answer written by the feature.
#[then(expr = "plan answers {string}")]
#[then(expr = "run answers {string}")]
fn answers(world: &mut Behavior, expected: String) {
    assert_eq!(
        world.result.as_bytes(),
        expected.into_bytes(),
        "service result for {}",
        world.input
    );
}
/// Discover every feature under the package's tests directory without following directory symlinks.
fn features() -> std::io::Result<Vec<std::path::PathBuf>> {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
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
fn check(features: &[::std::path::PathBuf]) -> ::std::vec::Vec<usize> {
    ::std::assert!(!features.is_empty(), "no acceptance features discovered");
    let parsed = features
        .iter()
        .map(|feature| {
            ::cucumber::gherkin::Feature::parse_path(
                feature,
                ::cucumber::gherkin::GherkinEnv::default(),
            )
            .map_err(::std::boxed::Box::new)
        })
        .collect::<::std::result::Result<::std::vec::Vec<_>, _>>();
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
        .collect::<::std::vec::Vec<_>>();
    ::std::assert!(
        scenarios.iter().all(|scenario| !scenario.steps.is_empty()),
        "every scenario has executable steps"
    );
    ::std::assert!(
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
            let expanded = ::cucumber::feature::Ext::expand_examples(source.clone());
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
async fn run(feature: ::std::path::PathBuf, expected_steps: usize) {
    let result = <Behavior as ::cucumber::World>::cucumber()
        .with_default_cli()
        .after(|_, _, scenario, finished, _| {
            Box::pin(async move {
                if matches!(finished, ::cucumber::event::ScenarioFinished::StepPassed) {
                    use std::io::Write as _;
                    let recorded =
                        writeln!(std::io::stdout().lock(), "OP_SCENARIO\t{}", scenario.name);
                    assert!(recorded.is_ok(), "write complete scenario receipt");
                }
            })
        })
        .fail_on_skipped()
        .run(feature)
        .await;
    let failed = ::cucumber::writer::Stats::<Behavior>::execution_has_failed(&result);
    let some_passed = ::cucumber::writer::Stats::<Behavior>::passed_steps(&result) != 0;
    ::std::assert!(!failed, "a step failed or was skipped");
    ::std::assert!(some_passed, "no step passed");
    ::std::assert_eq!(
        ::cucumber::writer::Stats::<Behavior>::passed_steps(&result),
        expected_steps,
        "every discovered scenario and example must execute"
    );
}

#[::tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    let features = features()?;
    let expected = check(&features);
    for (feature, expected_steps) in features.into_iter().zip(expected) {
        run(feature, expected_steps).await;
    }
    Ok(())
}

use builder::{execute, kernels, restore};
use instrumentation::Off;
use ryo_operators::{self as ops, Prepare as _};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    },
};
use tables::TestTable;
/// Prepare a two-step program against its declared dependency.
fn plan(input: &str) -> String {
    use ops::prepare::service;
    let rows = ops::OperatorCall::Rows(
        ops::RowsArguments {
            columns: vec!["id".to_owned().into()],
            rows: Vec::new(),
        }
        .into(),
    );
    let project = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["id".to_owned().into()],
    });
    let mut graph = service::logical_program();
    let _node = service::node(
        &mut graph,
        ops::LogicalNode {
            call: &rows,
            inputs: ops::PlanInputList(&[]),
            scope: ops::StepScope::PerFile,
        },
    );
    let refs = [ops::PlanInput::Node(
        if input == "reads earlier" { 0 } else { 2 }.into(),
    )];
    let _project = service::node(
        &mut graph,
        ops::LogicalNode {
            call: &project,
            inputs: ops::PlanInputList(&refs),
            scope: ops::StepScope::PerFile,
        },
    );
    let mut symbols = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    match service::PrepareService::new(
        kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&graph, &[], &mut symbols)
    {
        Ok(_) => "planned".into(),
        Err(fault) => format!("refused {fault:?}"),
    }
}
/// Run a real equality filter over the held input or its refusal.
fn observe(input: &str) -> String {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let column = ops::PlanExpression::Column(ops::ExpressionColumn {
        alias: ops::SourceAlias::Unwritten,
        column: "id".to_owned().into(),
    });
    let select = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![ops::SelectSource {
            step: 0.into(),
            alias: ops::SourceAlias::Unwritten,
        }],
        columns: ops::SelectedColumns::All,
        condition: ops::RowCondition::Tested(
            ops::PlanExpression::Compare(ops::RowComparison {
                left: Box::new(column),
                comparator: ops::Comparator::Equal,
                right: Box::new(ops::PlanExpression::Number(ops::PlanNumber::Whole(
                    2.into(),
                ))),
            })
            .into(),
        ),
        probe: ops::ProbeMark::Unmarked,
        count: ops::CountMark::Unmarked,
    });
    let tables = if input == "held" {
        vec![TestTable::from_rows(&shape, &[&[1], &[2]])]
    } else {
        Vec::new()
    };
    match restore(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &select,
        [ops::PlanInput::Relation(0.into())],
        &[shape],
        tables,
        Off,
    )
    .and_then(|mut work| execute(&mut work))
    {
        Ok(ops::NodeTable::Materialized(table)) => {
            assert!(
                table.names().eq(["id"]),
                "filter must preserve its input schema"
            );
            assert_eq!(
                table.rows_as_words(),
                vec![vec![2]],
                "filter must emit the matching row"
            );
            format!("{} row", usize::from(table.rows()))
        }
        Ok(_) => "empty".into(),
        Err(fault) => format!("refused {fault:?}"),
    }
}
