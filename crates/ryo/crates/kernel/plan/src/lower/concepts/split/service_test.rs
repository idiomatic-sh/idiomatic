//! Unit tests for per-rule step splitting and reachability counting.

use crate::cases::{ALPHA_ROOT_QUERY, pack_rule, parse_modules};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::lower::concepts::split::service::{count_reachable_steps, split_rule_steps};
use crate::lower::types::{PackPrograms, RuleEmit};
use instrumentation::Off;
use ryo_operators::{OperatorCatalog as _, OperatorCatalogService, RuleOrdinal};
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
    let ops = OperatorCatalogService::new(Off);
    let expanded = ExpansionService::new(Off).expand(ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &ops,
        },
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule_b = &expanded.rules[1];
    let split = split_rule_steps(
        &expanded.steps,
        RuleOrdinal::from(1_u32),
        &rule_b.emit,
        &|call| ops.inputs(call),
    );
    assert!(calls(&split.steps).len() < calls(&expanded.steps).len());
    let RuleEmit::Written(written) = split.emit else {
        panic!("expected written emit");
    };
    let count = count_reachable_steps(calls(&split.steps), written.step, &|call| ops.inputs(call));
    assert_eq!(
        u64::from(count),
        u64::try_from(calls(&split.steps).len()).unwrap_or(0)
    );
}
