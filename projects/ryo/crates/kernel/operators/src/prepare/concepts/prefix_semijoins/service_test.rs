use super::interface::PrefixSemijoinsServicePort;
use crate::compare::types::LiteralWord;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, FieldCondition, PrefixAtom, PrefixMaterializeMode, PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_probes;
use crate::{
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    prepare::service::PrepareService, prepare::types::PlanInput, prepare::types::TreeForm,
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
fn refresh_unfiltered_text_tracks_finite_kind_constraint() {
    let words = ryo_symbols::factory::new(Off);
    let planner = PrepareService::new(
        crate::test_worker::kernels(words.clone(), Off),
        words,
        crate::builder::relation_catalog(Off),
        Off,
    );
    check(&super::factory::new(
        &Off,
        &planner,
        prefix_probes::factory::new(&Off),
    ));
}

fn check(service: &impl PrefixSemijoinsServicePort) {
    let mut reg = RegState {
        expr: CompiledExpr::True,
        field: prefix_fields::field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Present,
        unfiltered_text_source: Presence::Absent,
    };
    assert_ne!(reg.unfiltered_text_source, Presence::Present);
    service.refresh_unfiltered_text(&mut reg);
    assert_eq!(reg.unfiltered_text_source, Presence::Present);

    reg.expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7)));
    service.refresh_unfiltered_text(&mut reg);
    assert_eq!(reg.unfiltered_text_source, Presence::Absent);
}

#[test]
fn unify_single_reg_probed_declines_missing_registers_or_unsatisfiable_fields() {
    let kit = Recorder::default();
    let owner = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        crate::builder::relation_catalog(kit.clone()),
        kit.clone(),
    );
    check_unification(&super::factory::new(
        owner.operation_observer(),
        &owner,
        prefix_probes::factory::new(owner.operation_observer()),
    ));
    let snapshot = kit.snapshot().unwrap();
    let entry = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_semijoins::service::unify_single_reg_probed"];
    assert_eq!(entry.calls, 4);
    assert_eq!(entry.outcomes["Unified"], 1);
    assert_eq!(entry.outcomes["Declined"], 3);
}

fn check_unification(owner: &impl PrefixSemijoinsServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain = prefix_fields::tree_source_chain(0.into(), &[0.into()], &shape).unwrap();
    let mut missing = chain.clone();
    missing.regs.clear();
    let mut impossible = chain.clone();
    impossible.regs[0].field = FieldCondition::Positive {
        words: Box::new([]),
        matches_empty: Presence::Absent,
    };
    for (source, index) in [(&chain, 1), (&impossible, 0)] {
        assert_eq!(
            owner.unify_single_reg_probed(
                &mut chain.clone(),
                source,
                PrefixReg(index),
                Presence::Present
            ),
            None
        );
    }
    assert_eq!(
        owner.unify_single_reg_probed(
            &mut chain.clone(),
            &missing,
            PrefixReg(0),
            Presence::Present
        ),
        None
    );
    let mut kept = chain.clone();
    let mut probed = chain;
    probed.regs[0].must_have_parent = Presence::Present;
    assert_eq!(
        owner.unify_single_reg_probed(&mut kept, &probed, PrefixReg(0), Presence::Present),
        Some(())
    );
    assert_eq!(kept.regs[0].must_have_parent, Presence::Present);
}

#[test]
fn antijoin_with_a_union_excludes_each_right_branch() {
    let words = ryo_symbols::factory::new(Off);
    let planner = PrepareService::new(
        crate::test_worker::kernels(words.clone(), Off),
        words,
        crate::builder::relation_catalog(Off),
        Off,
    );
    check_antijoin(&super::factory::new(
        &Off,
        &planner,
        prefix_probes::factory::new(&Off),
    ));
}

fn check_antijoin(service: &impl PrefixSemijoinsServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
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
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Antijoin(args.clone()),
        [source, PlanInput::Relation(1.into())],
        &[shape.clone(), shape.clone()],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let mut branches = [10_u64, 21].map(|kind| {
        let mut branch = prefix_fields::tree_source_chain(0.into(), &[], &shape).unwrap();
        branch.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        branch
    });
    assert_eq!(
        service
            .compile_antijoin_union(work.plan.as_ref(), bound, &args, &[], &branches[..1])
            .map(|chain| chain.checks.len()),
        Some(1_usize)
    );
    assert_eq!(
        service
            .compile_antijoin_union(work.plan.as_ref(), bound, &args, &[], &[])
            .map(|chain| chain.checks.len()),
        None
    );
    let attempt = |inputs: &[_]| {
        service.compile_antijoin_union(work.plan.as_ref(), bound, &args, &[], inputs)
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
