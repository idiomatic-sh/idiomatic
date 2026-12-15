//! Unit tests for per-rule step splitting and reachability counting.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::concepts::split::service::{StepReachability, split_rule_steps};
use crate::lower::service_test::lower_fixture::{pack_rule, parse_modules};
use crate::lower::types::{PackPrograms, RuleEmit};
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal};
use ryo_relations::CatalogService;

#[test]
fn split_extracts_only_reachable_steps_for_target_rule() {
    let pack = PackPrograms {
        rules: vec![
            pack_rule(0, "rule-a", ALPHA_ROOT_QUERY),
            pack_rule(
                1,
                "rule-b",
                "let c = select id, file, span from \"comment\";\nemit c subject \"file\" key(\"span\");",
            ),
        ],
        fragments: parse_modules(&[]),
    };
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded = crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off)
        .expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    let rule_b = &expanded.rules[1];
    let split = split_rule_steps(&expanded.steps, RuleOrdinal::from(1_u32), &rule_b.emit);
    assert!(calls(&split.steps).len() < calls(&expanded.steps).len());
    let RuleEmit::Written(written) = split.emit else {
        panic!("expected written emit");
    };
    let log = TestEventLog::default();
    let owner = StepReachability::new(log.clone());
    let point = "ryo_plan::lower::concepts::split::service::count_reachable_steps";
    assert_eq!(count_enters(&log.events(), point), 0);
    let count = owner.count_reachable_steps(&split.steps, written.step);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let outside = ryo_operators::StepNumber::from(calls(&split.steps).len());
    assert_eq!(
        u64::from(owner.count_reachable_steps(&split.steps, outside)),
        0
    );
    assert_eq!(count_leaves(&log.events(), point), 2);
    assert_eq!(
        u64::from(count),
        u64::try_from(calls(&split.steps).len()).unwrap_or(0)
    );
}
