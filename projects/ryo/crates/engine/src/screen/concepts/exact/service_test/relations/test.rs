//! Tree relations expose their precise scope and coverage.
use crate::scan::service_test as wiring;
use crate::screen::concepts::exact::interface::RelationFactsServicePort;
use instrumentation::Off;
use ryo_relations::catalog::types::{FactForm, NodeExtent, Relation, RowScope};
#[test]
fn relations_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl RelationFactsServicePort) {
    assert_eq!(service.scope_of(Relation::SyntaxTree), RowScope::File);
    assert_eq!(
        service.fact_form(Relation::SyntaxTree),
        FactForm::NodeTable(NodeExtent::Own)
    );
    assert_eq!(
        service.fact_form(Relation::SemanticSyntax),
        FactForm::NodeTable(NodeExtent::Embedded)
    );
}
