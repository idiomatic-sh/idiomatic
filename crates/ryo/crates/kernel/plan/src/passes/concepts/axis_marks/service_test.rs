//! Unit tests for downstream column-use reachability and axis exists marking.

use crate::cases::single_pack;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::passes::concepts::axis_marks::service::{column_use, mark_axes};
use crate::passes::concepts::axis_marks::types::ColumnUse;
use crate::passes::concepts::expressions::types::ColumnTarget;
use crate::passes::concepts::reachability::types::Worked;
use instrumentation::Off;
use ryo_operators::{ExistsMark, OperatorCall, OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;

#[test]
fn mark_axes_marks_ancestor_axis_when_related_is_unused() {
    let query = "let nodes = select id, file, span from \"syntax-tree\";\n\
                 let dom = select id from \"syntax-tree\" where kind = \"alpha-root\";\n\
                 let rel = axis(from=nodes, relation=\"syntax-child\", direction=ancestor, domain=dom);\n\
                 let kept = select id, file, span from rel;\n\
                 emit kept subject \"file\" key(\"span\");";
    let pack = single_pack("r0", query);
    let mut expanded = ExpansionService::new(Off).expand(ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &OperatorCatalogService::new(Off),
        },
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let axis_idx = calls(&expanded.steps)
        .iter()
        .position(|call| matches!(call, OperatorCall::Axis(_)))
        .expect("axis step");
    let mut memo = vec![Worked::Open; calls(&expanded.steps).len()];
    assert_eq!(
        column_use(
            &expanded.steps,
            &mut memo,
            StepNumber::from(axis_idx),
            ColumnTarget("related")
        ),
        ColumnUse::Unused
    );
    let count = mark_axes(&mut expanded.steps);
    assert_eq!(count.0, 1);
    assert!(matches!(
        calls(&expanded.steps)[axis_idx],
        OperatorCall::Axis(axis) if axis.exists == ExistsMark::Marked
    ));
}
