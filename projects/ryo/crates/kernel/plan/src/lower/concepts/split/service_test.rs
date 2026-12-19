//! Unit tests for per-rule step splitting and reachability counting.

use super::interface::SplitServicePort;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};

use crate::cases_test::lower_fixture;
use crate::cases_test::lower_fixture::pack_rule;
use crate::expansion::types::RuleEmit;
use crate::lower::types::PackPrograms;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;

#[test]
fn split_extracts_only_reachable_steps_for_target_rule() {
    let log = TestEventLog::default();
    check(
        &super::factory::new(
            crate::expansion::concepts::state::factory::new(log.clone()),
            log.clone(),
        ),
        &log,
    );
}
fn check(owner: &impl SplitServicePort, log: &TestEventLog) {
    let pack = PackPrograms {
        rules: vec![
            pack_rule(0, "rule-a", ALPHA_ROOT_QUERY),
            pack_rule(
                1,
                "rule-b",
                "let c = select id, file, span from \"comment\";\nemit c subject \"file\" key(\"span\");",
            ),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule_b = &expanded.rules[1];
    let split = owner.split_rule_steps(&expanded.steps, RuleOrdinal::from(1_u32), &rule_b.emit);
    assert!(split.steps[..].len() < expanded.steps[..].len());
    let RuleEmit::Written(written) = split.emit else {
        panic!("expected written emit");
    };

    let point = "ryo_plan::lower::concepts::split::service::count_reachable_steps";
    assert_eq!(count_enters(&log.events(), point), 0);
    let count = owner.count_reachable_steps(&split.steps, written.step);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let outside = StepNumber::from(split.steps[..].len());
    assert_eq!(
        u64::from(owner.count_reachable_steps(&split.steps, outside)),
        0
    );
    assert_eq!(count_leaves(&log.events(), point), 2);
    assert_eq!(
        u64::from(count),
        u64::try_from(split.steps[..].len()).unwrap_or(0)
    );
}
