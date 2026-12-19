use super::super::super::interface::PrefixProbesServicePort;
use super::super::super::schema::{SiblingPredicates, SiblingSide};
use crate::compare::types::{Comparator, Scalar};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::PrefixColMap;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::types::ExistentialCheck;
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, Lowering, NodeCheck, PrefixReg, ProbeStep,
};
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

#[test]
fn bind_sibling_requires_a_single_strict_ordinal_comparison_on_one_parent() {
    let kit = Recorder::default();
    check(&super::super::super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_probes::service::bind_sibling"];
    assert_eq!(point.calls, 5);
    assert_eq!(point.outcomes["Declined"], 3);
    assert_eq!(point.outcomes["Bound"], 2);
}

fn check(owner: &impl PrefixProbesServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "ordinal".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Edges(0.into(), &[2.into()], &shape)).unwrap();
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
        owner.bind_sibling(side(0), side(1), SiblingPredicates(&[&inclusive])),
        Lowering::Declined
    );
    assert!(
        Option::<ExistentialCheck>::from(owner.bind_sibling(
            side(0),
            side(1),
            SiblingPredicates(&[&strict, &strict])
        ))
        .is_none()
    );
    assert!(
        Option::<ExistentialCheck>::from(owner.bind_sibling(
            side(0),
            SiblingSide {
                parent: PrefixReg(1),
                ..side(1)
            },
            SiblingPredicates(&[&strict])
        ))
        .is_none()
    );
    let reversed_check = ExistentialCheck {
        host: PrefixReg(1),
        polarity: CheckPolarity::Exists,
        host_cond: NodeCheck::default(),
        steps: Box::new([ProbeStep::ToSibling {
            self_field: FieldCondition::default(),
            ordinal_cmp: Some(Comparator::Less),
            target: NodeCheck {
                must_have_parent: Presence::Present,
                ..NodeCheck::default()
            },
        }]),
    };
    let expected = Lowering::Compiled(reversed_check);
    assert_eq!(
        owner.bind_sibling(side(0), side(1), SiblingPredicates(&[&reversed])),
        expected
    );
    let probe = Option::<ExistentialCheck>::from(owner.bind_sibling(
        side(0),
        side(1),
        SiblingPredicates(&[&strict]),
    ))
    .unwrap();
    assert_eq!(probe.host, PrefixReg(1));
    assert!(matches!(
        probe.steps.as_ref(),
        [ProbeStep::ToSibling {
            ordinal_cmp: Some(Comparator::Greater),
            ..
        }]
    ));
}
