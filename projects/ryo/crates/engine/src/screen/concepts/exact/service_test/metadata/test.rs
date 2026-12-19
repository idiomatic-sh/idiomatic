//! Tree metadata and calls retain their declared meaning.
use crate::scan::service_test as wiring;
use crate::screen::concepts::exact::interface::SourceMetadataServicePort;
use crate::screen::concepts::exact::types::FactKeyColumn;
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::PreparedNode;
use ryo_relations::catalog::types::{
    Expansions, FactForm, NodeExtent, Relation, TreeCoverage, TreeReading,
};
#[test]
fn metadata_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl SourceMetadataServicePort) {
    assert_eq!(
        service.covers_own_tree(Relation::SyntaxTree, Expansions::Excluded),
        TreeCoverage::OwnTree
    );
    assert_eq!(
        service.tree_reading(Relation::SyntaxTree),
        TreeReading::Nodes
    );
    let (plan, projection, _, _, _) = super::super::build_b4_propagation_plan();
    assert_eq!(
        service.operator_name(PreparedNode::from((&plan, projection)).call),
        OperatorName::Project
    );
    assert_eq!(
        service.key_column_for(Relation::SyntaxTree, FactForm::NodeTable(NodeExtent::Own)),
        FactKeyColumn::Unindexed
    );
}
