use super::super::super::interface::PrefixSemijoinsServicePort;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::types::{FieldCondition, Lowering, PrefixReg};
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_patterns;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::concepts::prefix_probes;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

#[test]
fn unify_single_reg_probed_declines_missing_registers_or_unsatisfiable_fields() {
    let kit = Recorder::default();
    check(&super::super::super::factory::new(
        kit.clone(),
        prefix_patterns::factory::new(
            kit.clone(),
            crate::kernel_fixture::symbols(kit.clone()),
            prefix_predicates::factory::new(kit.clone()),
            prefix_fields::factory::new(kit.clone()),
        ),
        prefix_probes::factory::new(kit.clone()),
    ));
    let snapshot = kit.snapshot().unwrap();
    let entry = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_semijoins::service::unify_single_reg_probed"];
    assert_eq!(entry.calls, 4);
    assert_eq!(entry.outcomes["Unified"], 1);
    assert_eq!(entry.outcomes["Declined"], 3);
}

fn check(owner: &impl PrefixSemijoinsServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain = Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[0.into()], &shape))
        .unwrap();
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
            Lowering::Declined
        );
    }
    assert_eq!(
        owner.unify_single_reg_probed(
            &mut chain.clone(),
            &missing,
            PrefixReg(0),
            Presence::Present
        ),
        Lowering::Declined
    );
    let mut kept = chain.clone();
    let mut probed = chain;
    probed.regs[0].must_have_parent = Presence::Present;
    assert_eq!(
        owner.unify_single_reg_probed(&mut kept, &probed, PrefixReg(0), Presence::Present),
        Lowering::Compiled(())
    );
    assert_eq!(kept.regs[0].must_have_parent, Presence::Present);
}
