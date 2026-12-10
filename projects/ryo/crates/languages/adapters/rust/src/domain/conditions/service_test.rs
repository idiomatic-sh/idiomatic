//! Unit tests for the `conditions` domain service.

use super::interface::Conditions as _;
use super::service::ConditionsService;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Scenarios exercising `ConditionsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Returns the unconditional platform condition (empty text).
    Unconditional,
}

/// Case table for `conditions`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("unconditional_platform_condition_is_empty"),
    word: Word::Succeeds,
    input: || Scenario::Unconditional,
    expect: Expect::Value(""),
}];

/// Runs one `conditions` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Unconditional => {
            let cond = ConditionsService.unconditional();
            Box::leak(cond.0.into_string().into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
