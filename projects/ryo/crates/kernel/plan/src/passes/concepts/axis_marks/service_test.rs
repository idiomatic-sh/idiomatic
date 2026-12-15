//! Unit tests for downstream column-use reachability and axis exists marking.
use super::interface::AxisMarksServicePort;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service as expansion;
use crate::lower_fixture;
use crate::passes::concepts::axis_marks::types::ColumnUse;
use crate::passes::concepts::plan_expressions::types::{ColumnTarget, MarkCount};
use crate::passes::concepts::reachability::types::Worked;
use crate::passes::concepts::{plan_expressions, reachability};
use instrumentation::Off;
use ryo_operators::{ExistsMark, OperatorCall, OperatorCatalogService, OperatorItems, StepNumber};
use ryo_relations::CatalogService;

#[test]
fn mark_axes_marks_ancestor_axis_when_related_is_unused() {
    let log = TestEventLog::default();
    let expressions = plan_expressions::factory::new(log.clone());
    let analysis = reachability::factory::new(log.clone(), expressions.clone());
    check(
        &super::factory::new(log.clone(), expressions, analysis),
        &log,
    );
}

fn check(owner: &impl AxisMarksServicePort, log: &TestEventLog) {
    let query = "let nodes = select id, file, span from \"syntax-tree\";\n\
                 let dom = select id from \"syntax-tree\" where kind = \"alpha-root\";\n\
                 let rel = axis(from=nodes, relation=\"syntax-child\", direction=ancestor, domain=dom);\n\
                 let kept = select id, file, span from rel;\n\
                 emit kept subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let mut expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let axis_idx = expansion::calls(&expanded.steps)
        .iter()
        .position(|call| matches!(call, OperatorCall::Axis(_)))
        .expect("axis step");

    let mut memo = vec![Worked::Open; expansion::calls(&expanded.steps).len()];
    assert_eq!(
        owner.column_use(
            &expanded.steps,
            &mut memo,
            StepNumber::from(axis_idx),
            ColumnTarget("related")
        ),
        ColumnUse::Unused
    );

    let point = "ryo_plan::passes::concepts::axis_marks::service::mark_axes";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.pushdown_axis_domains(&mut expanded.steps),
        MarkCount(0)
    );
    assert_eq!(owner.mark_axes(&mut expanded.steps), MarkCount(1));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert!(matches!(
        expansion::calls(&expanded.steps)[axis_idx],
        OperatorCall::Axis(axis) if axis.exists == ExistsMark::Marked
    ));
}
