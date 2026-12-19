//! Unit tests for the `conditions` domain service.
use super::interface::ConditionsServicePort;
use super::types::PlatformCondition;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::paths::types::Asked;
use crate::domain::rust_targets::types::Platform;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project::RestrictedPaths;

/// Scenarios exercising `crate::factory::platform_batch(QuietKit)`.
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
            let mut pending = Asked::default();
            let first = Platform("cfg(unix)".into());
            let other = Platform("cfg(windows)".into());
            let _previous = pending
                .seen
                .insert(first.clone(), PlatformCondition("unix".into()));
            let _new = pending.wanted.insert(other.clone());
            let mut restricted = Asked::default();
            let _added = restricted.wanted.insert(other.clone());
            let policy = super::factory::new(
                RestrictedPaths(crate::domain::paths::factory::new(QuietKit)),
                QuietKit,
            );
            assert!(policy.pending(&mut restricted).is_empty());
            assert!(restricted.wanted.is_empty() && restricted.seen.is_empty());
            let mut calls = 0_usize;
            let batch = crate::factory::platform_batch(QuietKit);
            for _ in 0..2 {
                for platform in batch.pending(&mut pending) {
                    calls += 1;
                    let answer = PlatformCondition(platform.0.clone());
                    let _answer = pending.seen.insert(platform, answer);
                }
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
            let cond = crate::factory::platform_batch(QuietKit).unconditional();
            Box::leak(cond.0.into_string().into_boxed_str())
        }
    }
}

fn check(service: &impl ConditionsServicePort) {
    assert_eq!(&*service.unconditional().0, "");
}

#[test]
fn succeeds() {
    let service = super::factory::new(crate::domain::paths::factory::new(QuietKit), QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
