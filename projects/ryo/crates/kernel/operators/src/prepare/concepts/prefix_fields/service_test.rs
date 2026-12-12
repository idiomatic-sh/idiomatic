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
use ryo_symbols::{FrozenDictionary, Intern as _};
use ryo_table::{CellKind, CellWord};
use ryo_tree::Presence;

#[test]
fn field_algebra_preserves_empty_and_disjunction_semantics() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let empty_id = dict.intern([].as_slice().into());
    let left_id = dict.intern(b"left".as_slice().into());
    let right_id = dict.intern(b"right".as_slice().into());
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
    let res =
        compile_field_scalar(&or_scalar, PrefixColMap::Single(&cols), &dict).expect("or field");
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
    let emp_cond = compile_field_scalar(&eq_empty, PrefixColMap::Single(&cols), &dict)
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
