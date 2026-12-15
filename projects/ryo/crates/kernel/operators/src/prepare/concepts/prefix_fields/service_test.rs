//! Unit proofs for `prefix_fields::service` field algebra and `NO_FIELD` semantics.
#![cfg(test)]

use super::service::{
    and_field, compile_field_scalar, field_always, field_is_false, negate_field, or_field,
};
use crate::compare::types::{Comparator, LiteralWord, Scalar};
use crate::prepare::concepts::prefix::schema::PrefixColMap;
use crate::prepare::concepts::prefix::types::{
    FieldCondition, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};
use ryo_table::{CellKind, CellWord};
use ryo_tree::Presence;

#[test]
fn field_algebra_preserves_empty_and_disjunction_semantics() {
    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let mut dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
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
    let res = compile_field_scalar(
        &or_scalar,
        PrefixColMap::Single(&cols),
        Some(LiteralWord(u64::from(empty_w))),
    )
    .expect("or field");
    assert_eq!(res.reg, PrefixReg(1));
    let cond = res.cond;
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
    let narrowed = and_field(cond.clone(), ne_left);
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
    let emp_cond = compile_field_scalar(
        &eq_empty,
        PrefixColMap::Single(&cols),
        Some(LiteralWord(u64::from(empty_w))),
    )
    .expect("empty field")
    .cond;
    assert_eq!(
        emp_cond,
        FieldCondition::Positive {
            words: Box::new([LiteralWord(u64::from(empty_w))]),
            matches_empty: Presence::Present,
        }
    );
    let unioned = or_field(cond, emp_cond);
    assert!(matches!(
        unioned,
        FieldCondition::Positive {
            matches_empty: Presence::Present,
            ..
        }
    ));
    assert_eq!(
        field_is_false(&negate_field(field_always())),
        Presence::Present
    );
}

#[test]
fn bind_nodes_declines_an_impossible_field_kind_or_residual_without_partial_checks() {
    use super::interface::NodeBinding as _;
    use crate::prepare::concepts::prefix::schema::{CompiledExpr, RegState};
    use crate::prepare::concepts::prefix::types::PrefixAtom;
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    let kind = |word| CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(word)));
    let reg = |word| RegState {
        expr: kind(word),
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    };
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
        assert!(owner.bind_nodes(&[reg(1), impossible]).is_none());
    }
    let checks = owner.bind_nodes(&[reg(9), reg(1)]).unwrap();
    assert_eq!(
        checks
            .into_iter()
            .map(|check| check.required_kinds.into_vec())
            .collect::<Vec<_>>(),
        [vec![LiteralWord(9)], vec![LiteralWord(1)]]
    );
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_fields::service::bind_nodes"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Declined"], 3);
    assert_eq!(point.outcomes["Bound"], 1);
}
