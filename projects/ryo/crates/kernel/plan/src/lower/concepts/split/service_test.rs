//! Unit tests for per-rule step splitting and reachability counting.
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service as expansion;
use crate::lower::concepts::split::service as split;
use crate::lower::concepts::split::service::StepReachability;
use crate::lower::types::{PackPrograms, RuleEmit};
use crate::lower_fixture;
use crate::lower_fixture::pack_rule;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, OperatorItems, RuleOrdinal, StepNumber};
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
        fragments: lower_fixture::parse_modules(&[]),
    };
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule_b = &expanded.rules[1];
    let split = split::split_rule_steps(&expanded.steps, RuleOrdinal::from(1_u32), &rule_b.emit);
    assert!(
        crate::expansion::service::calls(&split.steps).len()
            < crate::expansion::service::calls(&expanded.steps).len()
    );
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
    let outside = StepNumber::from(expansion::calls(&split.steps).len());
    assert_eq!(
        u64::from(owner.count_reachable_steps(&split.steps, outside)),
        0
    );
    assert_eq!(count_leaves(&log.events(), point), 2);
    assert_eq!(
        u64::from(count),
        u64::try_from(crate::expansion::service::calls(&split.steps).len()).unwrap_or(0)
    );
}
