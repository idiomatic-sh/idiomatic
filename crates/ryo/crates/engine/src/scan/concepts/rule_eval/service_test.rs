//! Unit tests for `rule_eval::service` (`EvalServices` and `NodeRunTarget`).

use super::service::{EvalServices, NodeRunTarget};
use ryo_operators::{PlanNodeId, PreparedProgram};
use ryo_relations::CatalogService;

#[test]
fn eval_services_and_node_run_target_are_copy() {
    let pass = 1_u8;
    let runner = 2_u8;
    let instruments = 3_u8;
    let services = EvalServices {
        pass: &pass,
        runner: &runner,
        catalog: &CatalogService,
        instruments: &instruments,
    };
    let copied = services;
    assert_eq!(*copied.pass, 1_u8);
    assert_eq!(*copied.runner, 2_u8);

    let plan = PreparedProgram::default();
    let target = NodeRunTarget {
        runner: &runner,
        catalog: &CatalogService,
        plan: &plan,
        node: PlanNodeId::from(0_u32),
    };
    let target_copy = target;
    assert_eq!(target_copy.node, PlanNodeId::from(0_u32));
}
