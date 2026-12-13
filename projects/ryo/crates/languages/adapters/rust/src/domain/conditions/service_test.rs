//! Unit tests for the `conditions` domain service.

use super::interface::{Batch as _, Conditions as _};
use super::service::ConditionsService;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Scenarios exercising `ConditionsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Returns the unconditional platform condition (empty text).
    Unconditional,
    /// Resolve pending platforms once, retaining previous answers.
    Pending,
}

/// Case table for `conditions`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unconditional_platform_condition_is_empty"),
        word: Word::Succeeds,
        input: || Scenario::Unconditional,
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("resolves_new_platforms_once_without_replacing_previously_seen_answers"),
        word: Word::Succeeds,
        input: || Scenario::Pending,
        expect: Expect::Value("resolved"),
    },
];

/// Runs one `conditions` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Pending => {
            use super::types::PlatformCondition;
            use crate::domain::{paths::types::Asked, rust_targets::types::Platform};
            let mut pending = Asked::default();
            let first = Platform("cfg(unix)".into());
            let other = Platform("cfg(windows)".into());
            let _previous = pending
                .seen
                .insert(first.clone(), PlatformCondition("unix".into()));
            let _new = pending.wanted.insert(other.clone());
            let mut restricted = Asked::default();
            let _added = restricted.wanted.insert(other.clone());
            super::types::PlatformBatch::new(
                crate::fixtures::project::RestrictedPaths(
                    crate::domain::paths::service::PathsService::new(
                        crate::fixtures::contract::QuietKit,
                    ),
                ),
                crate::fixtures::contract::QuietKit,
            )
            .resolve(&mut restricted, |_| {
                panic!("restricted paths discard platform requests")
            });
            assert!(restricted.wanted.is_empty() && restricted.seen.is_empty());
            let mut calls = 0_usize;
            let batch = crate::platform_batch(crate::fixtures::contract::QuietKit);
            for _ in 0..2 {
                batch.resolve(&mut pending, |platform| {
                    calls += 1;
                    PlatformCondition(platform.0.clone())
                });
            }
            if calls == 1
                && pending.wanted.is_empty()
                && pending.seen.get(&first) == Some(&PlatformCondition("unix".into()))
                && pending.seen.get(&other) == Some(&PlatformCondition(other.0))
            {
                "resolved"
            } else {
                "wrong answers"
            }
        }
        Scenario::Unconditional => {
            let cond = ConditionsService::new(crate::fixtures::contract::QuietKit).unconditional();
            Box::leak(cond.0.into_string().into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
