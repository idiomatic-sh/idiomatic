//! Unit proofs for `prefix_patterns::service` edge chains, functional determination, and joins.
#![cfg(test)]
use super::interface::PrefixPatternsServicePort;
use super::schema::{Conjunct, PatternSelection, ResolvedInputChain};
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::{PrefixColMap, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::PrefixDedup;
use crate::prepare::concepts::prefix::types::{PrefixOutCol, PrefixPhysicalCol, PrefixReg};
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::steps::types::PlanNodeId;
use crate::{
    operator_catalog::types::OperatorCall, operator_catalog::types::UnionArguments,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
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
        Option::<ChainState>::from(TreeProjection::Edges(1.into(), &cols, &edges_shape()))
            .expect("edges chain");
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
    assert_eq!(
        PrefixDedup::from((&chain, PrefixDedup::None)),
        PrefixDedup::None
    );

    // Projecting only `child` still functionally determines `parent`.
    chain.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]);
    assert_eq!(
        PrefixDedup::from((&chain, PrefixDedup::None)),
        PrefixDedup::None
    );

    // Projecting only `parent` does NOT determine `child` (1-to-many fanout).
    chain.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]);
    assert_eq!(
        PrefixDedup::from((&chain, PrefixDedup::None)),
        PrefixDedup::Distinct
    );
}

#[test]
fn resolve_pair_inputs_declines_either_non_tree_source_and_preserves_order() {
    let kit = Recorder::default();
    let owner = super::factory::new(
        kit.clone(),
        crate::kernel_fixture::symbols(kit.clone()),
        prefix_predicates::factory::new(kit.clone()),
        prefix_fields::factory::new(kit.clone()),
    );
    check(&owner);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_patterns::service::resolve_pair_inputs"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Declined"], 2);
    assert_eq!(point.outcomes["Resolved"], 1);
}

fn check(owner: &impl PrefixPatternsServicePort) {
    let missing_right = pair_plan([tree(0), PlanInput::Relation(1.into())]);
    let missing_left = pair_plan([PlanInput::Relation(0.into()), tree(1)]);
    let pair = pair_plan([tree(0), tree(1)]);
    let expected = [0_u32, 1].map(|slot| ResolvedInputChain {
        chain: edge_chain(slot),
        is_direct: Presence::Present,
    });
    assert_eq!(
        owner.resolve_pair_inputs(missing_right.0.as_ref(), root(&missing_right), Chains(&[])),
        Lowering::Declined
    );
    assert_eq!(
        owner.resolve_pair_inputs(missing_left.0.as_ref(), root(&missing_left), Chains(&[])),
        Lowering::Declined
    );
    assert_eq!(
        owner.resolve_pair_inputs(pair.0.as_ref(), root(&pair), Chains(&[])),
        Lowering::Compiled(expected)
    );

    let chain = edge_chain(0);
    let columns = PrefixColMap::Single(&chain.output_cols);
    let mut compiler = PrefixCompiler::default();
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    assert_eq!(
        owner.compile_single_reg_select(
            &chain,
            PatternSelection(&select(0)),
            &dictionary,
            &mut compiler
        ),
        Lowering::Declined
    );
    let elements =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &edges_shape()))
            .unwrap();
    let mut element = elements.clone();
    element.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Kind)]);
    assert_eq!(
        owner.compile_single_reg_select(
            &elements,
            PatternSelection(&select(0)),
            &dictionary,
            &mut compiler
        ),
        Lowering::Compiled(element)
    );
    assert_eq!(
        owner.compile_single_reg_select(
            &elements,
            PatternSelection(&select(1)),
            &dictionary,
            &mut compiler
        ),
        Lowering::Declined
    );
    let holds = Scalar::Value(CellKind::Flag, 1_u64.into());
    let fails = Scalar::Value(CellKind::Flag, 0_u64.into());
    assert_eq!(
        owner.apply_one_conjunct(
            &mut chain.clone(),
            Conjunct(&holds),
            columns,
            &dictionary,
            &mut compiler
        ),
        Lowering::Compiled(())
    );
    assert_eq!(
        owner.apply_one_conjunct(
            &mut chain.clone(),
            Conjunct(&fails),
            columns,
            &dictionary,
            &mut compiler
        ),
        Lowering::Declined
    );
    let mut child = chain.clone();
    child.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]);
    assert_eq!(
        owner.compile_multi_reg_select(
            &chain,
            PatternSelection(&select(0)),
            &dictionary,
            &mut compiler
        ),
        Lowering::Compiled(child)
    );
    assert_eq!(
        owner.compile_multi_reg_select(
            &chain,
            PatternSelection(&select(1)),
            &dictionary,
            &mut compiler
        ),
        Lowering::Declined
    );
}

fn tree(slot: u32) -> PlanInput<'static> {
    PlanInput::Tree(TreeInput {
        relation: slot.into(),
        catalog: Relation::SyntaxChild,
        slot: usize::try_from(slot).unwrap().into(),
        form: TreeForm::Edges,
        columns: &[],
    })
}

fn select(source: usize) -> Selection {
    Selection {
        admission: None,
        candidates: Candidates::All,
        values: vec![Scalar::Column(source.into(), 1.into(), CellKind::Node)],
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        multiplicity: Multiplicity::All,
        plan: std::sync::Arc::default(),
    }
}

fn pair_plan(inputs: [PlanInput<'static>; 2]) -> (PreparedProgram, PlanNodeId) {
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &union,
        inputs,
        &[edges_shape(), edges_shape()],
        Vec::new(),
        Off,
    )
    .unwrap();
    (work.plan, work.node)
}

fn root(plan: &(PreparedProgram, PlanNodeId)) -> &BoundNode {
    Index::index(plan.0.as_ref(), plan.1)
}

fn edge_chain(slot: u32) -> ChainState {
    Option::<ChainState>::from(TreeProjection::Edges(slot.into(), &[], &edges_shape())).unwrap()
}
