//! Both projection paths preserve location, order and guard metadata.
use crate::scan::service_test as wiring;
use crate::screen::concepts::compile::types::ExactProjectionSpec;
use crate::screen::concepts::exact::interface::ProjectExactServicePort;
use crate::screen::concepts::{
    compile::constants::{DOMAIN_EMPTY, NEED_EMPTY},
    exact::types::{ExactField, LocationColumn, Proof},
};
use instrumentation::Off;
use ryo_operators::prepare::types::InputNumber;
use ryo_tree::tree_read::types::Presence;
#[test]
fn projections_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl ProjectExactServicePort) {
    let (plan, node, _, _, _) = super::super::build_b4_propagation_plan();
    let id = ExactField::Location(LocationColumn::Node);
    let file = ExactField::Location(LocationColumn::File);
    let span = ExactField::Location(LocationColumn::Span);
    let parent = super::super::projection_row(&[
        id.clone(),
        ExactField::Other,
        ExactField::Other,
        file.clone(),
        span.clone(),
    ]);
    let expected = Proof::Proven(super::super::projection_row(&[file, span, id]));

    let projection = ExactProjectionSpec {
        node,
        kept_input: InputNumber::from(0_usize),
        parent_row: &parent,
        out_domain: DOMAIN_EMPTY,
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        require_node_id: Presence::Present,
    };
    assert_eq!(
        service.project_exact_from_input(&plan, projection),
        expected
    );
    assert_eq!(
        service.project_exact_same_node(
            &plan,
            node,
            [&parent, &parent],
            DOMAIN_EMPTY,
            NEED_EMPTY,
            Box::new([])
        ),
        expected
    );
}
