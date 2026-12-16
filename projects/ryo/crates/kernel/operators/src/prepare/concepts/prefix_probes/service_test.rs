//! Unit proofs for `prepare::concepts::prefix_probes::service` existential and sibling probes.
#![cfg(test)]
use super::interface::PrefixProbesServicePort;
use super::schema::{SiblingPredicates, SiblingSide};
use crate::compare::types::Scalar;
use crate::compare::types::{Comparator, LiteralWord};
use crate::operands::types::{Direction, ExistsMark};
use crate::operator_catalog::types::{AntijoinArguments, AxisArguments, OperatorCall};
use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::schema::{Chains, PrefixColMap, TreeProjection};
use crate::prepare::concepts::prefix::types::ExistentialCheck;
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::{AntijoinRegPair, AxisPatternDir};
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, Lowering, NodeCheck, PatternGuard, PrefixAtom, PrefixDedup,
    PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg, ProbeStep,
};
use crate::prepare::types::{PlanInput, PreparedProgram};
use crate::prepare::types::{TreeForm, TreeInput};
use crate::steps::types::PlanNodeId;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

mod sibling;

#[test]
fn sibling_axis_and_antijoin_probes_respect_tree_bindings() {
    check(&super::factory::new(Off));
}

fn check(service: &impl PrefixProbesServicePort) {
    let (sibling_chain, sibling) = sibling_probe();
    assert_eq!(
        service.chain_to_existential_check(
            &sibling_chain,
            PrefixReg(3),
            PrefixReg(0),
            CheckPolarity::NotExists
        ),
        Lowering::Declined
    );
    let expected_sibling = Lowering::Compiled(sibling);
    assert_eq!(
        service.chain_to_existential_check(
            &sibling_chain,
            PrefixReg(1),
            PrefixReg(0),
            CheckPolarity::Exists
        ),
        expected_sibling
    );
    let ordinal_edges = ordinal_chain();
    let side = |slot: usize| SiblingSide {
        chain: &ordinal_edges,
        parent: PrefixReg(0),
        columns: PrefixColMap::Side {
            source: slot.into(),
            cols: &ordinal_edges.output_cols,
        },
    };
    let ordinal = |slot: usize| Box::new(Scalar::Column(slot.into(), 0.into(), CellKind::Number));
    let inclusive = Scalar::Compare(Comparator::GreaterOrEqual, ordinal(1), ordinal(0));
    assert_eq!(
        service.bind_sibling(side(0), side(1), SiblingPredicates(&[&inclusive])),
        Lowering::Declined
    );

    let (axis_plan, axis_node, mut axis, related) = child_axis();
    let axis_bound = Index::index(axis_plan.as_ref(), axis_node);
    assert_eq!(
        service.compile_axis(axis_plan.as_ref(), axis_bound, &axis, Chains(&[])),
        Lowering::Compiled(related)
    );
    axis.direction = Direction::Deep;
    assert_eq!(
        service.compile_axis(axis_plan.as_ref(), axis_bound, &axis, Chains(&[])),
        Lowering::Declined
    );

    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["id".to_owned().into()],
        right_on: vec!["id".to_owned().into()],
    };
    let unknown = AntijoinArguments {
        right_on: vec!["missing".to_owned().into()],
        ..args.clone()
    };
    let shared = AntijoinRegPair {
        host: PrefixReg(0),
        rhs: PrefixReg(0),
    };
    assert_eq!(
        service.resolve_antijoin_pair(&chain, &chain, &shape, &shape, &args),
        Lowering::Compiled(shared)
    );
    assert_eq!(
        service.resolve_antijoin_pair(&chain, &chain, &shape, &shape, &unknown),
        Lowering::Declined
    );
    let (plan, node) = antijoin(&args, shape);
    let bound = Index::index(plan.as_ref(), node);
    let mut expected = chain;
    expected.checks.push(ExistentialCheck {
        host: PrefixReg(0),
        polarity: CheckPolarity::NotExists,
        host_cond: NodeCheck::default(),
        steps: Box::new([]),
    });
    assert_eq!(
        service.compile_antijoin(plan.as_ref(), bound, &args, Chains(&[])),
        Lowering::Compiled(expected)
    );
    assert_eq!(
        service.compile_antijoin(plan.as_ref(), bound, &unknown, Chains(&[])),
        Lowering::Declined
    );

    verify_negative_sibling(service, &sibling_chain);
}

fn verify_negative_sibling(service: &impl PrefixProbesServicePort, sibling_chain: &ChainState) {
    let probe = Option::<ExistentialCheck>::from(service.chain_to_existential_check(
        sibling_chain,
        PrefixReg(1),
        PrefixReg(0),
        CheckPolarity::NotExists,
    ))
    .expect("sibling probe");
    assert_eq!(probe.polarity, CheckPolarity::NotExists);
    assert_eq!(probe.steps.len(), 1_usize);
    assert!(matches!(
        probe.steps[0],
        ProbeStep::ToSibling {
            ordinal_cmp: Some(Comparator::Greater),
            ..
        }
    ));
}

fn sibling_probe() -> (ChainState, ExistentialCheck) {
    let reg = |expr: CompiledExpr, must_have_parent: Presence| RegState {
        expr,
        field: FieldCondition::default(),
        must_have_parent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    };
    let sibling_chain = ChainState {
        elements_rel: Some(0.into()),
        edges_rel: Some(1.into()),
        regs: vec![
            reg(CompiledExpr::True, Presence::Absent),
            reg(
                CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(10))),
                Presence::Present,
            ),
            reg(
                CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(20))),
                Presence::Present,
            ),
        ],
        links: vec![
            ChainLink::ParentChild {
                parent: PrefixReg(0),
                child: PrefixReg(1),
            },
            ChainLink::ParentChild {
                parent: PrefixReg(0),
                child: PrefixReg(2),
            },
        ],
        guards: vec![PatternGuard::OrdinalCmp(
            PrefixReg(2),
            PrefixReg(1),
            Comparator::Greater,
        )],
        checks: Vec::new(),
        child_counts: Vec::new(),
        upstream_text_kinds: Vec::new(),
        upstream_text_fields: Vec::new(),
        rhs_text_kinds: Vec::new(),
        rhs_text_fields: Vec::new(),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
        output_cols: Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    };
    let child = |kind| NodeCheck {
        required_kinds: Box::new([LiteralWord(kind)]),
        must_have_parent: Presence::Present,
        ..NodeCheck::default()
    };
    let sibling = ExistentialCheck {
        host: PrefixReg(0),
        polarity: CheckPolarity::Exists,
        host_cond: child(10),
        steps: Box::new([ProbeStep::ToSibling {
            self_field: FieldCondition::default(),
            ordinal_cmp: Some(Comparator::Greater),
            target: child(20),
        }]),
    };
    (sibling_chain, sibling)
}

fn child_axis() -> (PreparedProgram, PlanNodeId, AxisArguments, ChainState) {
    let nodes = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let edges = Shape::from(
        ["parent", "child"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Node,
            })
            .to_vec(),
    );
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let link = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxChild,
        slot: 1.into(),
        form: TreeForm::Edges,
        columns: &[],
    });
    let args = AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: Direction::Child,
        exists: ExistsMark::Unmarked,
    };
    let work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Axis(args),
        [source, link, source],
        &[nodes.clone(), edges],
        Vec::new(),
        Off,
    )
    .unwrap();
    let mut expected =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &nodes)).unwrap();
    expected.edges_rel = Some(1.into());
    expected.regs.push(expected.regs[0].clone());
    expected.links.push(ChainLink::Axis {
        from: PrefixReg(0),
        related: PrefixReg(1),
        direction: AxisPatternDir::Child,
        domain: NodeCheck::default(),
        exists: ExistsMark::Unmarked,
    });
    expected.output_cols = Box::new([
        PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id),
        PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id),
    ]);
    (work.plan, work.node, args, expected)
}

fn antijoin(args: &AntijoinArguments, shape: Shape) -> (PreparedProgram, PlanNodeId) {
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Antijoin(args.clone()),
        [source, source],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    (work.plan, work.node)
}

fn ordinal_chain() -> ChainState {
    let shape = Shape::from(vec![ShapeColumn {
        name: "ordinal".to_owned().into(),
        kind: CellKind::Number,
    }]);

    Option::<ChainState>::from(TreeProjection::Edges(0.into(), &[2.into()], &shape)).unwrap()
}

#[test]
fn deep_traversal_cannot_be_lowered_to_a_directional_axis() {
    assert_eq!(Option::<AxisPatternDir>::from(Direction::Deep), None);
    assert_eq!(
        Option::<AxisPatternDir>::from(Direction::NearestAncestor),
        Some(AxisPatternDir::NearestAncestor)
    );
}
