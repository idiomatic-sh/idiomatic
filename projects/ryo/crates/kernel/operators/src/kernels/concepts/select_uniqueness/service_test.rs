//! Verify witness-dropping vs key-preserving multiplicity decisions for `Select`.
use super::service::select_multiplicity;
use crate::OperatorName;
use crate::compare::types::{Comparator, Scalar};
use crate::operator_catalog::collections::operators::select::types::Multiplicity;
use crate::test_operations::workload;
use instrumentation::Off;
use ryo_table::{CellKind, ColumnNumber, Shape, ShapeColumn};

fn shape_of(cols: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        cols.iter()
            .map(|(name, kind)| ShapeColumn {
                name: (*name).to_owned().into(),
                kind: *kind,
            })
            .collect::<Vec<_>>(),
    )
}

#[test]
fn witness_keeping_enrichment_stays_all_while_node_or_witness_drop_is_distinct_when_blind() {
    let mut work = workload(OperatorName::Select, 3, Off).expect("select workload");
    let enrich_left = shape_of(&[("node", CellKind::Node), ("kind", CellKind::Symbol)]);
    let syntax_right = shape_of(&[("id", CellKind::Node), ("text", CellKind::Symbol)]);
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(
            0.into(),
            ColumnNumber::from(0_u32),
            CellKind::Node,
        )),
        Box::new(Scalar::Column(
            1.into(),
            ColumnNumber::from(0_u32),
            CellKind::Node,
        )),
    );
    let kept_enrichment = vec![
        Scalar::Column(0.into(), ColumnNumber::from(0_u32), CellKind::Node),
        Scalar::Column(1.into(), ColumnNumber::from(1_u32), CellKind::Symbol),
    ];
    let parent_left = shape_of(&[("parent", CellKind::Node), ("id", CellKind::Node)]);
    let dropped_node_key = vec![
        Scalar::Column(0.into(), ColumnNumber::from(0_u32), CellKind::Node),
        Scalar::Column(1.into(), ColumnNumber::from(1_u32), CellKind::Symbol),
    ];
    let dropped_witness = vec![
        Scalar::Column(0.into(), ColumnNumber::from(1_u32), CellKind::Node),
        Scalar::Column(1.into(), ColumnNumber::from(1_u32), CellKind::Symbol),
    ];
    if let Some(bound) = work.plan.as_mut().nodes.get_mut(0) {
        bound.profile.multiplicity_blind = crate::prepare::types::MultiplicityBlindness::Blind;
        bound.producers = vec![
            crate::prepare::types::Producer::Node(0.into()),
            crate::prepare::types::Producer::Relation(0.into()),
        ];
    }
    assert_eq!(
        select_multiplicity(
            &work.plan,
            work.node,
            &[&enrich_left, &syntax_right],
            &condition,
            &kept_enrichment,
        ),
        Multiplicity::All,
        "enrichment join keeping all Node columns and equijoin witness must stay Multiplicity::All"
    );
    assert_eq!(
        select_multiplicity(
            &work.plan,
            work.node,
            &[&parent_left, &syntax_right],
            &condition,
            &dropped_node_key,
        ),
        Multiplicity::Distinct,
        "dropping a non-equijoined Node column (parent_rows pattern) must deduplicate"
    );
    assert_eq!(
        select_multiplicity(
            &work.plan,
            work.node,
            &[&parent_left, &syntax_right],
            &condition,
            &dropped_witness,
        ),
        Multiplicity::Distinct,
        "dropping the non-File equijoin witness under Blind multiplicity must deduplicate"
    );
}
