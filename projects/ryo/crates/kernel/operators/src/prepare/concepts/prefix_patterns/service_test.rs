//! Unit proofs for `prefix_patterns::service` edge chains, functional determination, and joins.
#![cfg(test)]
use super::interface::PrefixPatternsServicePort as _;
use super::service;
use super::service::output_determines_all_regs;
use crate::prepare::concepts::prefix::types::{PrefixOutCol, PrefixPhysicalCol, PrefixReg};
use crate::{
    operator_catalog::types::OperatorCall, operator_catalog::types::UnionArguments,
    prepare::service::PrepareService, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

fn edges_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("parent")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("child")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("ordinal")),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("field")),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
    ])
}

#[test]
fn edges_chain_maps_physical_columns_and_child_determines_parent() {
    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut chain =
        service::edges_source_chain(1.into(), &cols, &edges_shape()).expect("edges chain");
    assert_eq!(chain.regs.len(), 2_usize);
    assert_eq!(chain.output_cols.len(), 5_usize);
    assert_eq!(chain.regs[1].must_have_parent, Presence::Present);
    assert_eq!(
        chain.output_cols[2],
        PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Ordinal)
    );
    assert_eq!(
        chain.output_cols[3],
        PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Field)
    );
    assert_eq!(output_determines_all_regs(&chain), Presence::Present);

    // Projecting only `child` still functionally determines `parent`.
    chain.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]);
    assert_eq!(output_determines_all_regs(&chain), Presence::Present);

    // Projecting only `parent` does NOT determine `child` (1-to-many fanout).
    chain.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]);
    assert_eq!(output_determines_all_regs(&chain), Presence::Absent);
}

#[test]
fn resolve_pair_inputs_declines_either_non_tree_source_and_preserves_order() {
    let kit = Recorder::default();
    let owner = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        crate::builder::relation_catalog(kit.clone()),
        kit.clone(),
    );
    let tree = |slot: u32| {
        PlanInput::Tree(TreeInput {
            relation: slot.into(),
            catalog: Relation::SyntaxChild,
            slot: usize::try_from(slot).unwrap().into(),
            form: TreeForm::Edges,
            columns: &[],
        })
    };
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let attempt = |inputs| {
        let work = crate::test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &union,
            inputs,
            &[edges_shape(), edges_shape()],
            Vec::new(),
            Off,
        )
        .unwrap();
        owner.resolve_pair_inputs(
            work.plan.as_ref(),
            Index::index(work.plan.as_ref(), work.node),
            &[],
        )
    };
    assert!(attempt([tree(0), PlanInput::Relation(1.into())]).is_none());
    assert!(attempt([PlanInput::Relation(0.into()), tree(1)]).is_none());
    let [left, right] = attempt([tree(0), tree(1)]).unwrap();
    assert_eq!(left.chain.edges_rel, Some(0.into()));
    assert_eq!(right.chain.edges_rel, Some(1.into()));
    assert_eq!(left.is_direct, Presence::Present);
    assert_eq!(right.is_direct, Presence::Present);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_patterns::service::resolve_pair_inputs"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Declined"], 2);
    assert_eq!(point.outcomes["Resolved"], 1);
}
