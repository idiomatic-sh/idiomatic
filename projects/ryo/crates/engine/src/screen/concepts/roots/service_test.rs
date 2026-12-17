//! Tests for crossing domain-step extraction.
use super::interface::RootsServicePort;
use super::service::single_domain_step;
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{RootCertificate, RootIndex};
use instrumentation::Off;
use ryo_operators::steps::types::StepNumber;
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

#[test]
fn certificates_are_unique_and_ordered_by_root() {
    check(&super::factory::new(Off));
}
fn check(service: &impl RootsServicePort) {
    let certificate = |root| RootCertificate {
        root: RootIndex(root),
        nodes: DOMAIN_ANY,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: Box::new([]),
    };
    let mut certificates = vec![certificate(1), certificate(0), certificate(1)];
    let expected = vec![certificate(0), certificate(1)];
    assert_ne!(certificates, expected);
    service.finalize(&mut certificates);
    assert_eq!(certificates, expected);
}
