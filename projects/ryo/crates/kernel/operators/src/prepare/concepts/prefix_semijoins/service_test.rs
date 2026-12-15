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
