//! Verify flat compiled predicates and projections match exact scalar and null semantics.
use super::interface::FlatEvalServicePort as _;
use super::schema::{FlatCheck, FlatProj, FlatVerdict};
use super::service;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, LiteralWord, Membership, Scalar, SymbolSet};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};

#[derive(Clone, Copy)]
struct SliceCol<'a>(&'a [u64]);

impl ColumnRead for SliceCol<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        self.0.get(idx).copied().unwrap_or(u64::MAX).into()
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

fn never_fallback(_: &Scalar, _: &[RowNumber]) -> Result<ScalarCell, OperatorFault> {
    panic!("compiled check must not invoke fallback")
}

#[test]
fn compiled_checks_cover_equalities_and_nulls() {
    let left_vals = [10_u64, 20, u64::MAX, (-5_i64).cast_unsigned()];
    let right_vals = [10_u64, 30, u64::MAX, 5];
    let columns = vec![vec![SliceCol(&left_vals), SliceCol(&right_vals)]];

    let col_eq_col = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
    );
    let col_ne_col = Scalar::Compare(
        Comparator::NotEqual,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
    );
    let eq_literal = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, 20.into())),
    );
    let ne_literal = Scalar::Compare(
        Comparator::NotEqual,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, 20.into())),
    );

    let checks_col_eq = service::compile_checks(&[&col_eq_col], &columns);
    assert_eq!(
        service::eval_checks(&checks_col_eq, &[0.into()], &mut never_fallback).expect("row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(&checks_col_eq, &[2.into()], &mut never_fallback).expect("null"),
        FlatVerdict::Fails
    );

    let checks_col_ne = service::compile_checks(&[&col_ne_col], &columns);
    assert_eq!(
        service::eval_checks(&checks_col_ne, &[0.into()], &mut never_fallback).expect("row 0"),
        FlatVerdict::Fails
    );
    assert_eq!(
        service::eval_checks(&checks_col_ne, &[1.into()], &mut never_fallback).expect("row 1"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(&checks_col_ne, &[2.into()], &mut never_fallback).expect("null"),
        FlatVerdict::Holds
    );

    let checks_lit_eq = service::compile_checks(&[&eq_literal], &columns);
    assert_eq!(
        service::eval_checks(&checks_lit_eq, &[1.into()], &mut never_fallback).expect("row 1"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(&checks_lit_eq, &[2.into()], &mut never_fallback).expect("null"),
        FlatVerdict::Fails
    );

    let checks_lit_ne = service::compile_checks(&[&ne_literal], &columns);
    assert_eq!(
        service::eval_checks(&checks_lit_ne, &[0.into()], &mut never_fallback).expect("row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(&checks_lit_ne, &[2.into()], &mut never_fallback).expect("null"),
        FlatVerdict::Fails
    );
}

#[test]
fn compiled_checks_cover_member_sets() {
    let left_vals = [10_u64, 20, u64::MAX, 30];
    let columns = vec![vec![SliceCol(&left_vals)]];
    let set = [10, 20].into_iter().map(LiteralWord).collect::<SymbolSet>();
    let in_set = Scalar::MemberSet(
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        CellKind::Symbol,
        set.clone(),
        Membership::Inside,
    );
    let not_in_set = Scalar::MemberSet(
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        CellKind::Symbol,
        set.clone(),
        Membership::Outside,
    );
    let not_eq_set = Scalar::MemberSet(
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        CellKind::Symbol,
        set,
        Membership::OutsidePresent,
    );

    assert_eq!(
        service::eval_checks(
            &service::compile_checks(&[&in_set], &columns),
            &[0.into()],
            &mut never_fallback
        )
        .expect("in row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(
            &service::compile_checks(&[&not_in_set], &columns),
            &[2.into()],
            &mut never_fallback
        )
        .expect("not in null"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(
            &service::compile_checks(&[&not_eq_set], &columns),
            &[2.into()],
            &mut never_fallback
        )
        .expect("not eq null"),
        FlatVerdict::Fails
    );
    assert_eq!(
        service::eval_checks(
            &service::compile_checks(&[&not_eq_set], &columns),
            &[3.into()],
            &mut never_fallback
        )
        .expect("not eq present"),
        FlatVerdict::Holds
    );
}

#[test]
fn compiled_checks_cover_orderings_constants_and_projections() {
    let left_vals = [10_u64, 20, u64::MAX, (-5_i64).cast_unsigned()];
    let right_vals = [10_u64, 30, u64::MAX, 5];
    let columns = vec![vec![SliceCol(&left_vals), SliceCol(&right_vals)]];

    let always_true = Scalar::Value(CellKind::Flag, 1.into());
    let always_false = Scalar::Value(CellKind::Flag, 0.into());
    assert!(service::compile_checks(&[&always_true], &columns).is_empty());
    let false_checks = service::compile_checks(&[&always_false], &columns);
    assert!(matches!(false_checks.as_slice(), [FlatCheck::AlwaysFails]));
    assert_eq!(
        service::eval_checks(&false_checks, &[0.into()], &mut never_fallback).expect("false"),
        FlatVerdict::Fails
    );

    let signed_lt = Scalar::Compare(
        Comparator::Less,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Number)),
    );
    let signed_neg = Scalar::Compare(
        Comparator::Less,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, 0.into())),
    );
    let unsigned_gt = Scalar::Compare(
        Comparator::Greater,
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Node)),
        Box::new(Scalar::Value(CellKind::Node, 25.into())),
    );

    let checks_signed = service::compile_checks(&[&signed_lt, &signed_neg], &columns);
    assert_eq!(
        service::eval_checks(&checks_signed, &[3.into()], &mut never_fallback).expect("neg"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(&checks_signed, &[0.into()], &mut never_fallback).expect("pos"),
        FlatVerdict::Fails
    );

    let checks_unsigned = service::compile_checks(&[&unsigned_gt], &columns);
    assert_eq!(
        service::eval_checks(&checks_unsigned, &[1.into()], &mut never_fallback).expect("gt"),
        FlatVerdict::Holds
    );
    assert_eq!(
        service::eval_checks(&checks_unsigned, &[0.into()], &mut never_fallback).expect("not gt"),
        FlatVerdict::Fails
    );

    let proj_exprs = vec![
        Scalar::Column(0.into(), 0.into(), CellKind::Node),
        Scalar::Value(CellKind::Number, 42.into()),
    ];
    let kit = Recorder::default();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let projs = kernels.compile_projections(&proj_exprs, &columns);
    assert!(matches!(projs[0], FlatProj::Column { .. }));
    assert!(matches!(projs[1], FlatProj::Value(_)));
    assert_eq!(
        u64::from(service::eval_proj(&projs[0], &[1.into()], &mut never_fallback).expect("col")),
        20
    );
    assert_eq!(
        u64::from(service::eval_proj(&projs[1], &[1.into()], &mut never_fallback).expect("val")),
        42
    );
    assert_eq!(
        service::eval_proj(&projs[0], &[], &mut never_fallback),
        Err(OperatorFault::MissingInput)
    );
    let fallback = [Scalar::Column(4.into(), 0.into(), CellKind::Node)];
    let invalid = kernels.compile_projections(&fallback, &columns);
    assert!(matches!(invalid[0], FlatProj::Fallback(_)));
    assert_eq!(
        service::eval_proj(&invalid[0], &[0.into()], &mut |_, _| Err(
            OperatorFault::WrongBinding
        )),
        Err(OperatorFault::WrongBinding)
    );
    let snapshot = kit.snapshot().expect("projections closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::flat_eval::service::compile_projections"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.counts["columns"], 3);
}
