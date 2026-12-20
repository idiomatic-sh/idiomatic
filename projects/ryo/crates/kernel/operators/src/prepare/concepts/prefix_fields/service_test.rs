//! Unit proofs for `prefix_fields::service` field algebra and `NO_FIELD` semantics.
#![cfg(test)]
use super::interface::PrefixFieldsServicePort;
use crate::compare::types::{Comparator, LiteralWord, Scalar};
use crate::prepare::concepts::prefix::schema::FieldBinding;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixColMap, RegState};
use crate::prepare::concepts::prefix::types::FieldConstraint;
use crate::prepare::concepts::prefix::types::{
    FieldCondition, PrefixAtom, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix::types::{Lowering, NodeCheck};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::Presence;

#[test]
fn field_algebra_preserves_empty_and_disjunction_semantics() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let empty_id = fixture_words.intern(&mut dict, [].as_slice().into());
    let left_id = fixture_words.intern(&mut dict, b"left".as_slice().into());
    let right_id = fixture_words.intern(&mut dict, b"right".as_slice().into());
    let cols = [PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Field)];
    let left_w = CellWord::from(u64::from(u32::from(left_id)));
    let right_w = CellWord::from(u64::from(u32::from(right_id)));
    let empty_w = CellWord::from(u64::from(u32::from(empty_id)));

    let or_scalar = Scalar::Or(
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
            Box::new(Scalar::Value(CellKind::Symbol, left_w)),
        )),
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
            Box::new(Scalar::Value(CellKind::Symbol, right_w)),
        )),
    );
    let owner = super::factory::new(Off);
    let empty = TextLookup::Found(empty_id);
    let reg = || RegState {
        expr: CompiledExpr::True,
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    };
    let mut regs = [reg(), reg()];
    assert_eq!(
        owner.bind_field(&mut regs, &or_scalar, PrefixColMap::Single(&cols), empty),
        FieldBinding::Applied
    );
    assert_eq!(regs[0].field, FieldCondition::default());
    let cond = regs[1].field.clone();
    assert_eq!(
        cond,
        FieldCondition::Positive {
            words: Box::new([
                LiteralWord(u64::from(left_w)),
                LiteralWord(u64::from(right_w))
            ]),
            matches_empty: Presence::Absent,
        }
    );

    let ne_left = FieldCondition::Negative {
        words: Box::new([LiteralWord(u64::from(left_w))]),
        matches_empty: Presence::Present,
    };
    let narrowed = cond.clone() & ne_left;
    assert_eq!(
        narrowed,
        FieldCondition::Positive {
            words: Box::new([LiteralWord(u64::from(right_w))]),
            matches_empty: Presence::Absent,
        }
    );

    let eq_empty = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, empty_w)),
    );
    assert_eq!(
        owner.bind_field(&mut regs, &eq_empty, PrefixColMap::Single(&cols), empty),
        FieldBinding::Impossible
    );
    regs[1] = reg();
    assert_eq!(
        owner.bind_field(&mut regs, &eq_empty, PrefixColMap::Single(&cols), empty),
        FieldBinding::Applied
    );
    let emp_cond = regs[1].field.clone();
    assert_eq!(
        emp_cond,
        FieldCondition::Positive {
            words: Box::new([LiteralWord(u64::from(empty_w))]),
            matches_empty: Presence::Present,
        }
    );
    let unioned = cond | emp_cond;
    assert!(matches!(
        unioned,
        FieldCondition::Positive {
            matches_empty: Presence::Present,
            ..
        }
    ));
    assert_eq!(
        FieldConstraint::from(&!FieldCondition::default()),
        FieldConstraint::Never
    );
}

#[test]
fn bind_nodes_declines_an_impossible_field_kind_or_residual_without_partial_checks() {
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
    check(&owner);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_fields::service::bind_nodes"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Declined"], 3);
    assert_eq!(point.outcomes["Bound"], 1);
}

fn check(owner: &impl PrefixFieldsServicePort) {
    let kind = |word| CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(word)));
    let reg = |word| RegState {
        expr: kind(word),
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    };
    let value = Scalar::Value(CellKind::Flag, 1.into());
    assert_eq!(
        owner.bind_field(
            &mut [reg(2)],
            &value,
            PrefixColMap::Single(&[]),
            TextLookup::Missing
        ),
        FieldBinding::NotField
    );
    for impossible in [
        RegState {
            field: FieldCondition::Positive {
                words: Box::new([]),
                matches_empty: Presence::Absent,
            },
            ..reg(4)
        },
        RegState {
            expr: CompiledExpr::And(vec![kind(2), kind(3)]),
            ..reg(4)
        },
        RegState {
            expr: CompiledExpr::False,
            ..reg(4)
        },
    ] {
        assert_eq!(owner.bind_nodes(&[reg(1), impossible]), Lowering::Declined);
    }
    let expected = [9, 1].map(|word| NodeCheck {
        required_kinds: Box::new([LiteralWord(word)]),
        ..NodeCheck::default()
    });
    assert_eq!(
        owner.bind_nodes(&[reg(9), reg(1)]),
        Lowering::Compiled(crate::prepare::concepts::prefix::types::BoundNodeChecks(
            expected.to_vec()
        ))
    );
}
