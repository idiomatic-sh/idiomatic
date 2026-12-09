//! Unit tests for lowering `join(...)` sugar calls into two-source `Select` steps.

use crate::cases::{check_query, single_pack};
use crate::expansion::concepts::join::service::lower_join_select;
use crate::expansion::concepts::state::types::{OperatorSpelling, ProgramScope};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use ryo_ryoql::Expression;

#[test]
fn lower_join_call_lowers_two_relation_inputs_into_select() {
    let source = "let j = join(left=\"syntax-tree\", right=\"comment\", left-on=[\"file\"], right-on=[\"file\"], output={id: [\"left\", \"id\"], file: [\"left\", \"file\"], span: [\"left\", \"span\"]});\n\
                  emit j subject \"file\" key(\"span\");";
    let checked = check_query(source);
    let Expression::Call(call) = &checked.linked.steps[0].expression else {
        panic!("expected join call");
    };
    let direct = lower_join_select(
        OperatorSpelling("join"),
        StepNumber::from(0_usize),
        StepNumber::from(1_usize),
        &call.arguments,
        &ProgramScope::default(),
    )
    .expect("direct join select");
    assert!(matches!(
        direct,
        OperatorCall::Select(select) if select.sources.len() == 2
    ));

    let pack = single_pack("join-rule", source);
    let ops = OperatorCatalogService::new(Off);
    let expanded = ExpansionService::new(&CatalogService, &ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert!(expanded.unplanned.is_empty(), "{:?}", expanded.unplanned);
    assert!(calls(&expanded.steps).iter().any(|step_call| matches!(
        step_call,
        OperatorCall::Select(select) if select.sources.len() == 2
    )));
}
