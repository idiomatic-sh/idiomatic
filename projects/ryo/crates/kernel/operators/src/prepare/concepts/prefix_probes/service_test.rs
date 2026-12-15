//! Unit proofs for `prepare::concepts::prefix_probes::service` existential and sibling probes.
#![cfg(test)]
use super::interface::PrefixProbesServicePort;
use super::schema::{SiblingPredicates, SiblingSide};
use crate::compare::types::{Comparator, LiteralWord, Scalar};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::{
    ChainLink, ChainState, CompiledExpr, PrefixColMap, RegState,
};
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, PatternGuard, PrefixAtom, PrefixDedup, PrefixMaterializeMode, PrefixOutCol,
    PrefixPhysicalCol, PrefixReg, ProbeStep,
};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_patterns::service as prefix_patterns;
use crate::prepare::service::PrepareService;
use crate::{
    operands::types::Direction, operands::types::ExistsMark,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::AxisArguments,
    operator_catalog::types::OperatorCall, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

#[test]
fn converts_linear_and_sibling_chains_into_existential_checks() {
    check(&super::factory::new(Off));
}

fn check(service: &impl PrefixProbesServicePort) {
    let reg = |expr: CompiledExpr, must_have_parent: Presence| RegState {
        expr,
        field: prefix_fields::field_always(),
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
    assert_eq!(
        service
            .chain_to_existential_check(
                &sibling_chain,
                PrefixReg(3),
                PrefixReg(0),
                CheckPolarity::NotExists
            )
            .compiled()
            .map(|probe| probe.polarity),
        None
    );
    assert_eq!(
        service
            .chain_to_existential_check(
                &sibling_chain,
                PrefixReg(1),
                PrefixReg(0),
                CheckPolarity::Exists
            )
            .compiled()
            .map(|probe| probe.polarity),
        Some(CheckPolarity::Exists)
    );
    let check = service
        .chain_to_existential_check(
            &sibling_chain,
            PrefixReg(1),
            PrefixReg(0),
            CheckPolarity::NotExists,
        )
        .compiled()
        .expect("sibling probe");
    assert_eq!(check.polarity, CheckPolarity::NotExists);
    assert_eq!(check.steps.len(), 1_usize);
    assert!(matches!(
        check.steps[0],
        ProbeStep::ToSibling {
            ordinal_cmp: Some(Comparator::Greater),
            ..
        }
    ));
}

#[test]
fn bind_sibling_requires_a_single_strict_ordinal_comparison_on_one_parent() {
    let kit = Recorder::default();
    let words = ryo_symbols::factory::new(kit.clone());
    let planner = PrepareService::new(
        crate::test_worker::kernels(words.clone(), kit.clone()),
        words.clone(),
        crate::builder::relation_catalog(kit.clone()),
        crate::builder::prefix_compiler(words, kit.clone()),
        kit.clone(),
    );
    check_sibling(&super::factory::new(planner.operation_observer().clone()));
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_probes::service::bind_sibling"];
    assert_eq!(point.calls, 5);
    assert_eq!(point.outcomes["Declined"], 3);
    assert_eq!(point.outcomes["Bound"], 2);
}

fn check_sibling(owner: &impl PrefixProbesServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "ordinal".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let chain = prefix_patterns::edges_source_chain(0.into(), &[2.into()], &shape).unwrap();
    let side = |slot: usize| SiblingSide {
        chain: &chain,
        parent: PrefixReg(0),
        columns: PrefixColMap::Side {
            source: slot.into(),
            cols: &chain.output_cols,
        },
    };
    let ordinal = |slot: usize| Box::new(Scalar::Column(slot.into(), 0.into(), CellKind::Number));
    let reversed = Scalar::Compare(Comparator::Less, ordinal(1), ordinal(0));
    let strict = Scalar::Compare(Comparator::Greater, ordinal(1), ordinal(0));
    let inclusive = Scalar::Compare(Comparator::GreaterOrEqual, ordinal(1), ordinal(0));
    assert_eq!(
        owner
            .bind_sibling(side(0), side(1), SiblingPredicates(&[&inclusive]))
            .compiled()
            .map(|probe| probe.host),
        None
    );
    assert!(
        owner
            .bind_sibling(side(0), side(1), SiblingPredicates(&[&strict, &strict]))
            .compiled()
            .is_none()
    );
    assert!(
        owner
            .bind_sibling(
                side(0),
                SiblingSide {
                    parent: PrefixReg(1),
                    ..side(1)
                },
                SiblingPredicates(&[&strict])
            )
            .compiled()
            .is_none()
    );
    assert_eq!(
        owner
            .bind_sibling(side(0), side(1), SiblingPredicates(&[&reversed]))
            .compiled()
            .map(|probe| probe.host),
        Some(PrefixReg(1))
    );
    let check = owner
        .bind_sibling(side(0), side(1), SiblingPredicates(&[&strict]))
        .compiled()
        .unwrap();
    assert_eq!(check.host, PrefixReg(1));
    assert!(matches!(
        check.steps.as_ref(),
        [ProbeStep::ToSibling {
            ordinal_cmp: Some(Comparator::Greater),
            ..
        }]
    ));
}

#[test]
fn antijoin_accepts_a_shared_id_key_and_declines_unrelated_columns() {
    check_antijoin(&super::factory::new(Off));
}

fn check_antijoin(service: &impl PrefixProbesServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain = prefix_fields::tree_source_chain(0.into(), &[], &shape).unwrap();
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
    assert_eq!(
        service
            .resolve_antijoin_pair(&chain, &chain, &shape, &shape, &args)
            .compiled()
            .map(|pair| pair.rhs),
        Some(PrefixReg(0))
    );
    assert_eq!(
        service
            .resolve_antijoin_pair(&chain, &chain, &shape, &shape, &unknown)
            .compiled()
            .map(|pair| pair.rhs),
        None
    );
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
    let bound = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(
        service
            .compile_antijoin(work.plan.as_ref(), bound, &args, Chains(&[]))
            .compiled()
            .map(|compiled| compiled.checks.len()),
        Some(1_usize)
    );
    assert_eq!(
        service
            .compile_antijoin(work.plan.as_ref(), bound, &unknown, Chains(&[]))
            .compiled()
            .map(|compiled| compiled.checks.len()),
        None
    );
}

#[test]
fn child_axis_adds_a_related_id_and_deep_axis_falls_back() {
    check_axis(&super::factory::new(Off));
}

fn check_axis(service: &impl PrefixProbesServicePort) {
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
    let mut args = AxisArguments {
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
        &[nodes, edges],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(
        service
            .compile_axis(work.plan.as_ref(), bound, &args, Chains(&[]))
            .compiled()
            .map(|compiled| compiled.output_cols),
        Some(Box::from([
            PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id),
            PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)
        ]))
    );
    args.direction = Direction::Deep;
    assert_eq!(
        service
            .compile_axis(work.plan.as_ref(), bound, &args, Chains(&[]))
            .compiled()
            .map(|compiled| compiled.output_cols),
        None
    );
}
