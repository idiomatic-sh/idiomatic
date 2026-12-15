use super::service::refresh_unfiltered_text;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::PrefixAtom;
use crate::prepare::concepts::prefix_fields::service::field_always;
use ryo_tree::tree_read::types::Presence;

#[test]
fn refresh_unfiltered_text_tracks_finite_kind_constraint() {
    let mut reg = RegState {
        expr: CompiledExpr::True,
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Present,
        unfiltered_text_source: Presence::Absent,
    };
    refresh_unfiltered_text(&mut reg);
    assert_eq!(reg.unfiltered_text_source, Presence::Present);

    reg.expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7)));
    refresh_unfiltered_text(&mut reg);
    assert_eq!(reg.unfiltered_text_source, Presence::Absent);
}

#[test]
fn unify_single_reg_probed_declines_missing_registers_or_unsatisfiable_fields() {
    use super::interface::PrefixSemijoinsServicePort as _;
    use crate::prepare::concepts::prefix::types::{FieldCondition, PrefixReg};
    use crate::prepare::concepts::prefix_fields::service::tree_source_chain;
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain = tree_source_chain(0.into(), &[0.into()], &shape).unwrap();
    let mut missing = chain.clone();
    missing.regs.clear();
    let mut impossible = chain.clone();
    impossible.regs[0].field = FieldCondition::Positive {
        words: Box::new([]),
        matches_empty: Presence::Absent,
    };
    for (source, index) in [(&missing, 0), (&chain, 1), (&impossible, 0)] {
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
    let mut kept = chain.clone();
    let mut probed = chain;
    probed.regs[0].must_have_parent = Presence::Present;
    assert_eq!(
        owner.unify_single_reg_probed(&mut kept, &probed, PrefixReg(0), Presence::Present),
        Some(())
    );
    assert_eq!(kept.regs[0].must_have_parent, Presence::Present);
    let snapshot = kit.snapshot().unwrap();
    let entry = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_semijoins::service::unify_single_reg_probed"];
    assert_eq!(entry.calls, 4);
    assert_eq!(entry.outcomes["Unified"], 1);
    assert_eq!(entry.outcomes["Declined"], 3);
}

#[test]
fn antijoin_with_a_union_excludes_each_right_branch() {
    use super::service::compile_antijoin_union;
    use crate::prepare::concepts::prefix::types::{
        CheckPolarity, PrefixMaterializeMode, PrefixReg,
    };
    use crate::prepare::concepts::prefix_fields::service::tree_source_chain;
    use crate::{AntijoinArguments, OperatorCall, PlanInput, TreeForm, TreeInput};
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };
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
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &OperatorCall::Antijoin(args.clone()),
        [source, PlanInput::Relation(1.into())],
        &[shape.clone(), shape.clone()],
        Vec::new(),
        instrumentation::Off,
    )
    .unwrap();
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    let mut branches = [10_u64, 21].map(|kind| {
        let mut branch = tree_source_chain(0.into(), &[], &shape).unwrap();
        branch.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        branch
    });
    let attempt =
        |inputs: &[_]| compile_antijoin_union(work.plan.as_ref(), bound, &args, &[], inputs);
    let result = attempt(&branches).expect("one anti-probe per union branch");
    assert_eq!(result.checks.len(), 2_usize);
    for (check, kind) in result.checks.iter().zip([10_u64, 21]) {
        assert_eq!(check.polarity, CheckPolarity::NotExists);
        assert_eq!(check.host, PrefixReg(0));
        assert_eq!(check.host_cond.required_kinds.as_ref(), [LiteralWord(kind)]);
        assert!(check.steps.is_empty());
    }
    assert!(attempt(&[]).is_none());
    branches[1].mode = PrefixMaterializeMode::Fallback;
    assert!(attempt(&branches).is_none());
}
