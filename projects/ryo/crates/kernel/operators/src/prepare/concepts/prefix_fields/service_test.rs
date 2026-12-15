//! Unit proofs for `prefix_fields::service` field algebra and `NO_FIELD` semantics.
#![cfg(test)]
use super::interface::PrefixFieldsServicePort as _;
use super::service;
use super::service::{field_is_false, negate_field};
use crate::compare::types::{Comparator, LiteralWord, Scalar};
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixColMap, RegState};
use crate::prepare::concepts::prefix::types::{
    FieldCondition, PrefixAtom, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::service::PrepareService;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::Presence;

#[test]
fn field_algebra_preserves_empty_and_disjunction_semantics() {
    let fixture_words = ryo_symbols::factory::new(Off);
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
    let res = service::compile_field_scalar(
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
    let narrowed = service::and_field(cond.clone(), ne_left);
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
    let emp_cond = service::compile_field_scalar(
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
    let unioned = service::or_field(cond, emp_cond);
    assert!(matches!(
        unioned,
        FieldCondition::Positive {
            matches_empty: Presence::Present,
            ..
        }
    ));
    assert_eq!(
        field_is_false(&negate_field(service::field_always())),
        Presence::Present
    );
}

#[test]
fn bind_nodes_declines_an_impossible_field_kind_or_residual_without_partial_checks() {
    let kit = Recorder::default();
    let owner = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        crate::builder::relation_catalog(kit.clone()),
        kit.clone(),
    );
    let kind = |word| CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(word)));
    let reg = |word| RegState {
        expr: kind(word),
        field: service::field_always(),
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
