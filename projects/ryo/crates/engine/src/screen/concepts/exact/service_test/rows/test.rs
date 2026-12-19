//! Tree roots retain exact locations through an explicit projection.
use crate::scan::service_test as wiring;
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::concepts::exact::interface::ExactRowsServicePort;
use crate::screen::concepts::{
    compile::constants::DOMAIN_EMPTY,
    exact::types::{ExactField, LocationColumn, Proof},
};
use instrumentation::Off;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::TreeForm;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::{schema::ColumnNumber, types::Count};
#[test]
fn rows_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl ExactRowsServicePort) {
    let (plan, node, _, _, _) = super::super::build_b4_propagation_plan();
    let id = ExactField::Location(LocationColumn::Node);
    let file = ExactField::Location(LocationColumn::File);
    let span = ExactField::Location(LocationColumn::Span);
    let parent = super::super::projection_row(&[
        id.clone(),
        ExactField::NodeKind,
        ExactField::NodeText,
        file.clone(),
        span.clone(),
    ]);
    let expected = Proof::Proven(super::super::projection_row(&[file, span, id]));

    let source = BoundSource::Tree {
        relation: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: [0_u32, 1, 2, 3, 4].map(ColumnNumber::from).into(),
    };
    assert_eq!(
        service.source_exact_row(&source, DOMAIN_EMPTY, &WitnessProgram::empty()),
        Proof::Proven(parent.clone())
    );
    assert_eq!(
        service.propagate_exact_row(&plan, node, DOMAIN_EMPTY, &[&parent]),
        expected
    );
}
