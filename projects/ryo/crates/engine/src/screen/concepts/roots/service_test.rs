//! Tests for crossing domain-step extraction.

use super::service::single_domain_step;
use ryo_operators::StepNumber;
use ryo_plan::partition::types::{CrossingBound, NodeDemand};
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::table::schema::ColumnNumber;

#[test]
fn single_domain_step_extracts_unique_origin_and_ignores_ancestor_bound() {
    let keyed = CrossingBound::KeyedBy {
        column: ColumnNumber::from(0_u32),
        nodes: NodeDemand::Column {
            step: StepNumber::from(4_usize),
            column: ColumnNumber::from(0_u32),
            keys: Vec::new(),
        },
    };
    assert_eq!(
        single_domain_step(&keyed),
        Some(StepNumber::from(4_usize)),
        "KeyedBy over a single step must resolve that step"
    );

    let union_two = CrossingBound::Reachable(NodeDemand::Union(vec![
        NodeDemand::Column {
            step: StepNumber::from(1_usize),
            column: ColumnNumber::from(0_u32),
            keys: Vec::new(),
        },
        NodeDemand::Below(
            Box::new(NodeDemand::Column {
                step: StepNumber::from(2_usize),
                column: ColumnNumber::from(0_u32),
                keys: Vec::new(),
            }),
            NodeExtent::Own,
        ),
    ]));
    assert_eq!(
        single_domain_step(&union_two),
        None,
        "Reachable spanning two distinct steps must return None"
    );

    let ancestor = CrossingBound::BelowAncestorDomain(StepNumber::from(3_usize));
    assert_eq!(
        single_domain_step(&ancestor),
        None,
        "BelowAncestorDomain must yield no domain step"
    );
}
