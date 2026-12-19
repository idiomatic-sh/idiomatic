//! Column resolution follows the source and projected tree provenance.
use crate::scan::service_test as wiring;
use crate::screen::concepts::exact::interface::ColumnAnalysisServicePort;
use crate::screen::concepts::exact::types::{
    ColumnProvenance, DomainColumnAlignment, NodeColumnAnchor, Proof, SourceColumnInfo,
};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::TreeForm;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count};

#[test]
fn columns_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl ColumnAnalysisServicePort) {
    let (plan, node, _, _, _) = super::super::build_b4_propagation_plan();
    let source = BoundSource::Tree {
        relation: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: (0_u32..5).map(ColumnNumber::from).collect(),
    };
    let kind = ColumnNumber::from(1_u32);
    let input = InputNumber::from(0_usize);
    let offers = FxHashMap::default();
    assert_eq!(
        service.find_source_column(&plan, &source, &super::super::col("kind")),
        Proof::Proven(SourceColumnInfo {
            column: kind,
            kind: CellKind::Symbol
        })
    );
    assert_eq!(
        service.input_column_kind(&plan, &source, kind),
        Proof::Proven(CellKind::Symbol)
    );
    assert_eq!(
        service.trace_column_provenance(&plan, node, input, kind, &offers),
        ColumnProvenance::SyntaxKind
    );
    assert_eq!(
        service.domain_column_alignment(
            &plan,
            node,
            input,
            kind,
            NodeColumnAnchor {
                domain: Some(ColumnNumber::from(0_u32)),
                anchor: None,
            },
            &offers
        ),
        DomainColumnAlignment::SameNode
    );
    assert_eq!(
        service.domain_column_alignment(
            &plan,
            node,
            input,
            kind,
            NodeColumnAnchor {
                domain: Some(kind),
                anchor: None,
            },
            &offers
        ),
        DomainColumnAlignment::Different
    );
}
