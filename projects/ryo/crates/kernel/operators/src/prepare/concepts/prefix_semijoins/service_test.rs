use super::interface::PrefixSemijoinsServicePort;
use super::schema::ProbedJoinSpec;
use crate::compare::types::LiteralWord;
use crate::compare::types::{Comparator, Scalar};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::types::{AntijoinArguments, OperatorCall};
use crate::prepare::concepts::prefix::schema::{
    ChainState, Chains, PrefixCompiler, TreeProjection,
};
use crate::prepare::concepts::prefix::schema::{CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::PrefixAtom;
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, ExistentialCheck, Lowering, NodeCheck, PrefixMaterializeMode, PrefixReg,
};
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_patterns;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::concepts::prefix_probes;
use crate::prepare::types::{PlanInput, PreparedProgram};
use crate::prepare::types::{TreeForm, TreeInput};
use crate::steps::types::PlanNodeId;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

mod unification;

#[test]
fn probe_keys_and_kind_filters_determine_semijoin_lowering() {
    let words = crate::kernel_fixture::symbols(Off);
    check(&super::factory::new(
        Off,
        prefix_patterns::factory::new(
            Off,
            words,
            prefix_predicates::factory::new(Off),
            prefix_fields::factory::new(Off),
        ),
        prefix_probes::factory::new(Off),
    ));
}

fn check(service: &impl PrefixSemijoinsServicePort) {
    let unfiltered = |unfiltered_text_source| RegState {
        expr: CompiledExpr::True,
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Present,
        unfiltered_text_source,
    };
    let mut reg = unfiltered(Presence::Absent);
    let expected = unfiltered(Presence::Present);
    assert_ne!(reg, expected);
    service.refresh_unfiltered_text(&mut reg);
    assert_eq!(reg, expected);

    reg.expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7)));
    let filtered = RegState {
        expr: CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7))),
        ..unfiltered(Presence::Absent)
    };
    assert_ne!(reg, filtered);
    service.refresh_unfiltered_text(&mut reg);
    assert_eq!(reg, filtered);

    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let id = |side: usize| Scalar::Column(side.into(), 0.into(), CellKind::Node);
    let select = |condition| Selection {
        admission: None,
        candidates: Candidates::All,
        values: vec![id(0)],
        condition,
        multiplicity: Multiplicity::All,
        plan: std::sync::Arc::default(),
    };
    let matched = select(Scalar::Compare(
        Comparator::Equal,
        Box::new(id(0)),
        Box::new(id(1)),
    ));
    let unrelated = select(Scalar::Value(CellKind::Flag, 1_u64.into()));
    let mut compiler = PrefixCompiler::default();
    let spec = ProbedJoinSpec {
        left: &chain,
        right: &chain,
        probed_side: 1.into(),
        selection: &matched,
        elements_rel: Some(0.into()),
        edges_rel: None,
        probed_direct: Presence::Present,
    };
    assert_eq!(
        service.compile_probed_semijoin(&spec, &dictionary, &mut compiler),
        Lowering::Compiled(chain.clone())
    );
    let cartesian = ProbedJoinSpec {
        selection: &unrelated,
        ..spec
    };
    assert_eq!(
        service.compile_probed_semijoin(&cartesian, &dictionary, &mut compiler),
        Lowering::Declined
    );

    let mut kept = chain.clone();
    let mut probed = chain;
    probed.regs[0].must_have_parent = Presence::Present;
    assert_eq!(
        service.unify_single_reg_probed(&mut kept, &probed, PrefixReg(0), Presence::Present),
        Lowering::Compiled(())
    );
    assert_eq!(kept.regs[0].must_have_parent, Presence::Present);
    assert_eq!(
        service.unify_single_reg_probed(&mut kept, &probed, PrefixReg(1), Presence::Present),
        Lowering::Declined
    );
    let (branches, excluded) = exclusions(&shape);
    let (plan, node, args) = antijoin(shape);
    let bound = Index::index(plan.as_ref(), node);
    assert_eq!(
        service.compile_antijoin_union(plan.as_ref(), bound, &args, Chains(&[]), &branches[..1]),
        Lowering::Compiled(excluded)
    );
    assert_eq!(
        service.compile_antijoin_union(plan.as_ref(), bound, &args, Chains(&[]), &[]),
        Lowering::Declined
    );

    verify_branches(service, &plan, node, &args, branches);
}

fn antijoin(shape: Shape) -> (PreparedProgram, PlanNodeId, AntijoinArguments) {
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["id".to_owned().into()],
        right_on: vec!["id".to_owned().into()],
    };
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::Antijoin(args.clone()),
        [source, PlanInput::Relation(1.into())],
        &[shape.clone(), shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    (work.plan, work.node, args)
}

fn exclusions(shape: &Shape) -> ([ChainState; 2], ChainState) {
    let branches = [10_u64, 21].map(|kind| {
        let mut branch =
            Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], shape)).unwrap();
        branch.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        branch
    });
    let mut excluded =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], shape)).unwrap();
    excluded.checks.push(ExistentialCheck {
        host: PrefixReg(0),
        polarity: CheckPolarity::NotExists,
        host_cond: NodeCheck {
            required_kinds: Box::new([LiteralWord(10)]),
            ..NodeCheck::default()
        },
        steps: Box::new([]),
    });
    (branches, excluded)
}

fn verify_branches(
    service: &impl PrefixSemijoinsServicePort,
    plan: &PreparedProgram,
    node: PlanNodeId,
    args: &AntijoinArguments,
    mut branches: [ChainState; 2],
) {
    let bound = Index::index(plan.as_ref(), node);
    let attempt = |inputs: &[_]| {
        Option::<ChainState>::from(service.compile_antijoin_union(
            plan.as_ref(),
            bound,
            args,
            Chains(&[]),
            inputs,
        ))
    };
    let result = attempt(&branches).expect("one anti-probe per union branch");
    assert_eq!(result.checks.len(), 2_usize);
    for (check, kind) in result.checks.iter().zip([10_u64, 21]) {
        assert_eq!(check.polarity, CheckPolarity::NotExists);
        assert_eq!(check.host, PrefixReg(0));
        assert_eq!(check.host_cond.required_kinds.as_ref(), [LiteralWord(kind)]);
        assert!(check.steps.is_empty());
    }
    branches[1].mode = PrefixMaterializeMode::Fallback;
    assert!(attempt(&branches).is_none());
}
