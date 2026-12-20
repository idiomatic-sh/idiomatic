//! The `reaching` service over a workspace that applies no rule, on values alone.

use super::service::reaches;
use crate::cases::{Case, CaseName, Expect, Word, run};
use tastemaker_values::domain::applications::service::known;
use tastemaker_values::domain::definitions::fixtures::bare;
use tastemaker_values::domain::entries::fixtures::without_params;
use tastemaker_values::domain::placement::service::place;
use tastemaker_values::domain::selectors::fixtures::refusing;

/// The files of the tree.
type Input = &'static [&'static str];
/// What the service answered, in words, empty when it is what the row expects.
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("a_workspace_that_applies_no_rule_reaches_nothing"),
    word: Word::Succeeds,
    input: || &["tastemaker.toml", "src/a/lib.txt"],
    expect: Expect::Value(String::new()),
}];

fn subject(files: Input) -> Value {
    let workspace = bare(files);
    let placement = match without_params(|writer| place(&workspace, &refusing, writer)) {
        Ok(placement) => placement,
        Err(error) => return format!("placing the bare workspace failed: {error}"),
    };
    let said = format!(
        "{} selections",
        reaches(
            &workspace,
            &placement,
            &[],
            &known(&workspace, &placement),
            tastemaker_values::domain::applications::types::Compilers {
                compile: &refusing,
                sets: &tastemaker_values::domain::selectors::fixtures::refusing_sets,
            },
        )
        .len()
    );
    if said == "0 selections" {
        String::new()
    } else {
        said
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
