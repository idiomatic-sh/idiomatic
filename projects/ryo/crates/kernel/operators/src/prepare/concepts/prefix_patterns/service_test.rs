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
        ryo_symbols::factory::new(kit.clone()),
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

fn check_pair_inputs(owner: &impl PrefixPatternsServicePort) {
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let restore = |inputs| {
        crate::test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &union,
            inputs,
            &[edges_shape(), edges_shape()],
            Vec::new(),
            Off,
        )
        .unwrap()
    };
    let missing_right = restore([tree(0), PlanInput::Relation(1.into())]);
    let missing_left = restore([PlanInput::Relation(0.into()), tree(1)]);
    let pair = restore([tree(0), tree(1)]);
    let expected = [0_u32, 1].map(|slot| ResolvedInputChain {
        chain: Option::<ChainState>::from(TreeProjection::Edges(slot.into(), &[], &edges_shape()))
            .unwrap(),
        is_direct: Presence::Present,
    });
    assert_eq!(
        owner.resolve_pair_inputs(
            missing_right.plan.as_ref(),
            Index::index(missing_right.plan.as_ref(), missing_right.node),
            Chains(&[])
        ),
        Lowering::Declined
    );
    assert_eq!(
        owner.resolve_pair_inputs(
            missing_left.plan.as_ref(),
            Index::index(missing_left.plan.as_ref(), missing_left.node),
            Chains(&[])
        ),
        Lowering::Declined
    );
    assert_eq!(
        owner.resolve_pair_inputs(
            pair.plan.as_ref(),
            Index::index(pair.plan.as_ref(), pair.node),
            Chains(&[])
        ),
        Lowering::Compiled(expected)
    );
}
fn check(owner: &impl PrefixPatternsServicePort) {
    check_pair_inputs(owner);
    let chain =
        Option::<ChainState>::from(TreeProjection::Edges(0.into(), &[], &edges_shape())).unwrap();
    let columns = PrefixColMap::Single(&chain.output_cols);
    let mut compiler = PrefixCompiler::default();
    let dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
    }
}
