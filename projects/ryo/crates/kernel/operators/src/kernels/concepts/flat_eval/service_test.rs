//! Verify flat compiled predicates and projections match exact scalar and null semantics.
use super::interface::{FlatCompilerServicePort, FlatEvalServicePort};
use super::schema::SelectScanPlan;
use super::schema::{
    Check, EmptySymbols, FlatCheck, FlatCol, FlatProj, FlatProjection, FlatVerdict,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::{
    Comparator, LiteralWord, Membership, Scalar, SourceColumns, SymbolSet,
};
use crate::kernels::concepts::flat_eval::schema::SelectionFilter;
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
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

/// Use the same compiler loan as the production selection worker.
pub(crate) fn open_compiler<'a, W, C>(
    worker: &'a W,
    columns: &'a [SourceColumns<C>],
) -> W::Compiler<'a, C>
where
    W: FlatEvalServicePort,
    C: ColumnRead,
{
    W::Compiler::from((worker, columns))
}
fn never_fallback(_: &Scalar, _: &[RowNumber]) -> Result<ScalarCell, OperatorFault> {
    panic!("compiled check must not invoke fallback")
}

#[test]
fn compiled_checks_cover_equalities_and_nulls() {
    let worker = super::factory::new(Off);
    let left_vals = [10_u64, 20, u64::MAX, (-5_i64).cast_unsigned()];
    let right_vals = [10_u64, 30, u64::MAX, 5];
    let columns = [SourceColumns(vec![
        SliceCol(&left_vals),
        SliceCol(&right_vals),
    ])];
    let compiler = open_compiler(&worker, &columns);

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

    let checks_col_eq = compiler.compile_checks(&[&col_eq_col], EmptySymbols::None);
    assert_eq!(
        compiler.predicate()(&checks_col_eq, &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(&checks_col_eq, &mut never_fallback)
            .evaluate(&[2.into()])
            .expect("null"),
        FlatVerdict::Fails
    );

    let checks_col_ne = compiler.compile_checks(&[&col_ne_col], EmptySymbols::None);
    assert_eq!(
        compiler.predicate()(&checks_col_ne, &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("row 0"),
        FlatVerdict::Fails
    );
    assert_eq!(
        compiler.predicate()(&checks_col_ne, &mut never_fallback)
            .evaluate(&[1.into()])
            .expect("row 1"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(&checks_col_ne, &mut never_fallback)
            .evaluate(&[2.into()])
            .expect("null"),
        FlatVerdict::Holds
    );

    let checks_lit_eq = compiler.compile_checks(&[&eq_literal], EmptySymbols::None);
    assert_eq!(
        compiler.predicate()(&checks_lit_eq, &mut never_fallback)
            .evaluate(&[1.into()])
            .expect("row 1"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(&checks_lit_eq, &mut never_fallback)
            .evaluate(&[2.into()])
            .expect("null"),
        FlatVerdict::Fails
    );

    let checks_lit_ne = compiler.compile_checks(&[&ne_literal], EmptySymbols::None);
    assert_eq!(
        compiler.predicate()(&checks_lit_ne, &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(&checks_lit_ne, &mut never_fallback)
            .evaluate(&[2.into()])
            .expect("null"),
        FlatVerdict::Fails
    );
}

#[test]
fn compiled_checks_cover_member_sets() {
    let worker = super::factory::new(Off);
    let left_vals = [10_u64, 20, u64::MAX, 30];
    let columns = [SourceColumns(vec![SliceCol(&left_vals)])];
    let compiler = open_compiler(&worker, &columns);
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
        compiler.predicate()(
            &compiler.compile_checks(&[&in_set], EmptySymbols::None),
            &mut never_fallback
        )
        .evaluate(&[0.into()])
        .expect("in row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(
            &compiler.compile_checks(&[&not_in_set], EmptySymbols::None),
            &mut never_fallback
        )
        .evaluate(&[2.into()])
        .expect("not in null"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(
            &compiler.compile_checks(&[&not_eq_set], EmptySymbols::None),
            &mut never_fallback
        )
        .evaluate(&[2.into()])
        .expect("not eq null"),
        FlatVerdict::Fails
    );
    assert_eq!(
        compiler.predicate()(
            &compiler.compile_checks(&[&not_eq_set], EmptySymbols::None),
            &mut never_fallback
        )
        .evaluate(&[3.into()])
        .expect("not eq present"),
        FlatVerdict::Holds
    );
}

#[test]
fn compiled_checks_cover_orderings_and_constants() {
    let worker = super::factory::new(Off);
    let left_vals = [10_u64, 20, u64::MAX, (-5_i64).cast_unsigned()];
    let right_vals = [10_u64, 30, u64::MAX, 5];
    let columns = [SourceColumns(vec![
        SliceCol(&left_vals),
        SliceCol(&right_vals),
    ])];
    let compiler = open_compiler(&worker, &columns);

    let always_true = Scalar::Value(CellKind::Flag, 1.into());
    let always_false = Scalar::Value(CellKind::Flag, 0.into());
    assert!(
        compiler
            .compile_checks(&[&always_true], EmptySymbols::None)
            .is_empty()
    );
    let false_checks = compiler.compile_checks(&[&always_false], EmptySymbols::None);
    assert!(matches!(
        false_checks.as_slice(),
        [FlatCheck(Check::AlwaysFails)]
    ));
    assert_eq!(
        compiler.predicate()(&false_checks, &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("false"),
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

    let checks_signed = compiler.compile_checks(&[&signed_lt, &signed_neg], EmptySymbols::None);
    assert_eq!(
        compiler.predicate()(&checks_signed, &mut never_fallback)
            .evaluate(&[3.into()])
            .expect("neg"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(&checks_signed, &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("pos"),
        FlatVerdict::Fails
    );

    let checks_unsigned = compiler.compile_checks(&[&unsigned_gt], EmptySymbols::None);
    assert_eq!(
        compiler.predicate()(&checks_unsigned, &mut never_fallback)
            .evaluate(&[1.into()])
            .expect("gt"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(&checks_unsigned, &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("not gt"),
        FlatVerdict::Fails
    );
}

#[test]
fn compiled_projections_preserve_values_and_propagate_faults() {
    let columns = [SourceColumns(vec![SliceCol(&[10, 20])])];
    let proj_exprs = vec![
        Scalar::Column(0.into(), 0.into(), CellKind::Node),
        Scalar::Value(CellKind::Number, 42.into()),
    ];
    let kit = Recorder::default();
    let recorded = super::factory::new(kit.clone());
    let kernels = open_compiler(&recorded, &columns);
    let projs = kernels.compile_projections(&proj_exprs);
    assert!(matches!(projs[0].0, FlatProjection::Column { .. }));
    assert!(matches!(projs[1].0, FlatProjection::Value(_)));
    assert_eq!(
        u64::from(
            kernels.projection()(&projs[0], &mut never_fallback)
                .evaluate(&[1.into()])
                .expect("col")
        ),
        20
    );
    assert_eq!(
        u64::from(
            kernels.projection()(&projs[1], &mut never_fallback)
                .evaluate(&[1.into()])
                .expect("val")
        ),
        42
    );
    assert_eq!(
        kernels.projection()(&projs[0], &mut never_fallback).evaluate(&[]),
        Err(OperatorFault::MissingInput)
    );
    let fallback = [Scalar::Column(4.into(), 0.into(), CellKind::Node)];
    let invalid = kernels.compile_projections(&fallback);
    assert!(matches!(invalid[0].0, FlatProjection::Fallback(_)));
    assert_eq!(
        kernels.projection()(&invalid[0], &mut |_: &Scalar, _: &[RowNumber]| Err(
            OperatorFault::WrongBinding
        ))
        .evaluate(&[0.into()]),
        Err(OperatorFault::WrongBinding)
    );
    let snapshot = kit.snapshot().expect("projections closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::flat_eval::service::compile_projections"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.counts["columns"], 3);
}

/// A contiguous source must never fall back to a translated cell read.
#[derive(Clone, Copy, Debug)]
struct DirectCol<'a>(&'a [CellWord]);
impl ColumnRead for DirectCol<'_> {
    fn at(&self, _row: RowNumber) -> CellWord {
        panic!("expected the compiler to hoist the slice")
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Contiguous(self.0)
    }
}

/// Expected instructions for the first input, including the exact expression
/// loaned to the fallback.
#[derive(Debug)]
enum ExpectedCheck<'a> {
    Equals(&'a [CellWord], CellWord),
    Fallback(&'a Scalar),
    Reject,
}

impl PartialEq<ExpectedCheck<'_>> for FlatCheck<'_, DirectCol<'_>> {
    fn eq(&self, other: &ExpectedCheck<'_>) -> bool {
        match (&self.0, other) {
            (
                Check::EqCK {
                    src,
                    col: FlatCol::Slice(words),
                    val,
                },
                ExpectedCheck::Equals(expected, key),
            ) => usize::from(*src) == 0 && words == expected && val == key,
            (Check::Fallback(term), ExpectedCheck::Fallback(expected)) => {
                std::ptr::eq(*term, *expected)
            }
            (Check::AlwaysFails, ExpectedCheck::Reject) => true,
            _ => false,
        }
    }
}

/// Expected source words, constants and expression loans in output order.
#[derive(Debug)]
enum ExpectedProjection<'a> {
    FirstColumn(&'a [CellWord]),
    Literal(CellWord),
    Fallback(&'a Scalar),
}

impl PartialEq<ExpectedProjection<'_>> for FlatProj<'_, DirectCol<'_>> {
    fn eq(&self, other: &ExpectedProjection<'_>) -> bool {
        match (&self.0, other) {
            (
                FlatProjection::Column {
                    src,
                    col: FlatCol::Slice(words),
                },
                ExpectedProjection::FirstColumn(expected),
            ) => usize::from(*src) == 0 && words == expected,
            (FlatProjection::Fallback(term), ExpectedProjection::Fallback(expected)) => {
                std::ptr::eq(*term, *expected)
            }
            (FlatProjection::Value(word), ExpectedProjection::Literal(expected)) => {
                word == expected
            }
            _ => false,
        }
    }
}

#[test]
fn the_scan_uses_direct_columns_and_the_selected_fallback() {
    let events = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "flat compiler",
        events: events.clone(),
    }));
    assert_eq!(
        events,
        Calls(
            "ryo_operators::kernels::concepts::flat_eval::service::compile_projections",
            4
        )
    );
}

/// Candidate selection and its remaining checks must agree on bucketing.
#[derive(Debug)]
struct ExpectedPlan<'a> {
    candidates: Candidates,
    checks: &'a [ExpectedCheck<'a>],
}
impl PartialEq<ExpectedPlan<'_>> for SelectScanPlan<'_, DirectCol<'_>> {
    fn eq(&self, other: &ExpectedPlan<'_>) -> bool {
        self.candidates == &other.candidates && self.checks.as_slice() == other.checks
    }
}

fn check<W>(service: &W)
where
    W: FlatEvalServicePort<Kit = ScanRecorder>,
{
    assert_eq!(service.observer().scope, "flat compiler");
    let source = [10_u64, 20, 10].map(CellWord::from);
    let columns = &[SourceColumns(vec![DirectCol(&source)])][..];
    let selection = selection();
    let one = 1_usize.into();
    let full = SelectionFilter::from((&selection, one, None, EmptySymbols::None)).0;
    let bucketed = SelectionFilter::from((&selection, one, Some(0.into()), EmptySymbols::None)).0;
    let symbols = [10_u64, 20, 10].map(CellWord::from);
    let equality = [ExpectedCheck::Equals(&symbols, 10.into())];
    let direct = ExpectedPlan {
        candidates: Candidates::Literal {
            column: 0.into(),
            key: 10.into(),
        },
        checks: &equality,
    };
    let bucket = ExpectedPlan {
        candidates: Candidates::All,
        checks: &[],
    };
    assert_eq!(
        W::Compiler::from((service, columns)).plan_select_scan(full),
        direct
    );
    assert_eq!(
        W::Compiler::from((service, columns)).plan_select_scan(bucketed),
        bucket
    );
    let yes = Scalar::Value(CellKind::Flag, 1.into());
    let no = Scalar::Value(CellKind::Flag, 0.into());
    let rejects = [ExpectedCheck::Reject];
    assert_eq!(
        W::Compiler::from((service, columns))
            .compile_checks(&[&yes, &no], EmptySymbols::None)
            .as_slice(),
        rejects
    );
    assert_eq!(
        W::Compiler::from((service, columns))
            .compile_checks(&[&selection.condition, &yes], EmptySymbols::None)
            .as_slice(),
        equality
    );
    let outputs = [
        ExpectedProjection::FirstColumn(&symbols),
        ExpectedProjection::Fallback(&selection.values[1]),
    ];
    assert_eq!(
        W::Compiler::from((service, columns))
            .compile_projections(&selection.values)
            .as_slice(),
        outputs
    );
    let values = [Scalar::Value(CellKind::Number, 43.into())];
    let constant = [ExpectedProjection::Literal(43.into())];
    assert_eq!(
        W::Compiler::from((service, columns))
            .compile_projections(&values)
            .as_slice(),
        constant
    );
    check_compiler(&W::Compiler::from((service, columns)));
}

#[test]
fn the_plan_checks_and_projections_borrow_the_original_column() {
    let worker = super::factory::new(Off);
    let symbols = [10_u64, 20, 10].map(CellWord::from);
    let columns = [SourceColumns(vec![DirectCol(&symbols)])];
    let service = open_compiler(&worker, &columns);
    let selection = selection();
    let plan = service.plan_select_scan(
        SelectionFilter::from((&selection, 1_usize.into(), None, EmptySymbols::None)).0,
    );
    let checks = service.compile_checks(&[&selection.condition], EmptySymbols::None);
    let projections = service.compile_projections(&selection.values);
    for compiled in [plan.checks.as_slice(), checks.as_slice()] {
        let [
            FlatCheck(Check::EqCK {
                col: FlatCol::Slice(words),
                ..
            }),
        ] = compiled
        else {
            panic!("expected a direct equality check")
        };
        assert!(std::ptr::eq(words.as_ptr(), symbols.as_ptr()));
        assert_eq!(words.len(), symbols.len());
    }
    let FlatProjection::Column {
        col: FlatCol::Slice(words),
        ..
    } = &projections[0].0
    else {
        panic!("expected a direct projection")
    };
    assert!(std::ptr::eq(words.as_ptr(), symbols.as_ptr()));
    assert_eq!(words.len(), symbols.len());
}

fn selection() -> Selection {
    let symbol = Scalar::Column(0.into(), 0.into(), CellKind::Symbol);
    Selection {
        admission: None,
        candidates: Candidates::Literal {
            column: 0.into(),
            key: 10.into(),
        },
        condition: Scalar::Compare(
            Comparator::Equal,
            Box::new(symbol),
            Box::new(Scalar::Value(CellKind::Symbol, 10.into())),
        ),
        multiplicity: Multiplicity::All,
        values: vec![
            Scalar::Column(0.into(), 0.into(), CellKind::Symbol),
            Scalar::Column(3.into(), 0.into(), CellKind::Number),
        ],
    }
}

fn check_compiler<'a>(service: &impl FlatCompilerServicePort<'a, DirectCol<'a>>) {
    let selection = selection();
    let one = 1_usize.into();
    let full = SelectionFilter::from((&selection, one, None, EmptySymbols::None)).0;
    let bucketed = SelectionFilter::from((&selection, one, Some(0.into()), EmptySymbols::None)).0;
    let symbols = [10_u64, 20, 10].map(CellWord::from);
    let direct = service.plan_select_scan(full);
    let bucket = service.plan_select_scan(bucketed);
    let residual = Scalar::Column(0.into(), 0.into(), CellKind::Flag);
    let expected = [
        ExpectedCheck::Equals(&symbols, 10.into()),
        ExpectedCheck::Fallback(&residual),
    ];
    let checks = service.compile_checks(&[&selection.condition, &residual], EmptySymbols::None);
    assert_eq!(checks.as_slice(), expected);
    let mut calls = Vec::new();
    let mut fallback = |term: &Scalar, rows: &[RowNumber]| {
        calls.push(u32::from(rows[0]));
        if matches!(term, Scalar::Column(_, _, CellKind::Number)) {
            Ok(ScalarCell(CellKind::Number, 92.into()))
        } else if matches!(term, Scalar::Column(_, _, CellKind::Flag)) {
            Ok(ScalarCell(CellKind::Flag, 1.into()))
        } else {
            Err(OperatorFault::WrongBinding)
        }
    };
    assert_eq!(
        service.predicate()(&bucket.checks, &mut fallback).evaluate(&[]),
        Ok(FlatVerdict::Holds)
    );
    assert_eq!(
        service.predicate()(&direct.checks, &mut fallback).evaluate(&[]),
        Err(OperatorFault::MissingInput)
    );
    {
        let mut gate = service.predicate()(&checks, &mut fallback);
        assert_eq!(gate.evaluate(&[1.into()]), Ok(FlatVerdict::Fails));
        assert_eq!(gate.evaluate(&[2.into()]), Ok(FlatVerdict::Holds));
        assert_eq!(gate.evaluate(&[]), Err(OperatorFault::MissingInput));
    }
    let projs = service.compile_projections(&selection.values);
    {
        let mut read = service.projection()(&projs[0], &mut fallback);
        assert_eq!(read.evaluate(&[1.into()]), Ok(20.into()));
        assert_eq!(read.evaluate(&[99.into()]), Ok(u64::MAX.into()));
    }
    assert_eq!(
        service.projection()(&projs[1], &mut fallback).evaluate(&[0.into()]),
        Ok(92.into())
    );
    assert_eq!(
        service.projection()(&projs[0], &mut fallback).evaluate(&[]),
        Err(OperatorFault::MissingInput)
    );
    let unknown = [Scalar::Column(4.into(), 0.into(), CellKind::Symbol)];
    let rejected = service.compile_checks(&[&unknown[0]], EmptySymbols::None);
    let missing = service.compile_projections(&unknown);
    assert_eq!(
        service.predicate()(&rejected, &mut fallback).evaluate(&[1.into()]),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service.projection()(&missing[0], &mut fallback).evaluate(&[2.into()]),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(calls, [2, 0, 1, 2]);
}

#[test]
fn bucket_exemption_does_not_cross_inputs_or_columns() {
    let left = [10_u64, 20].map(CellWord::from);
    let right = [20_u64, 30].map(CellWord::from);
    let columns = [
        SourceColumns(vec![DirectCol(&left)]),
        SourceColumns(vec![DirectCol(&right)]),
    ];
    let worker = super::factory::new(Off);
    let compiler = open_compiler(&worker, &columns);
    let select = selection();
    for (sources, bucket) in [(1_usize, 1_u32), (2, 0)] {
        let plan = compiler.plan_select_scan(
            SelectionFilter::from((
                &select,
                sources.into(),
                Some(bucket.into()),
                EmptySymbols::None,
            ))
            .0,
        );
        assert_eq!(
            plan.candidates,
            &Candidates::Literal {
                column: 0.into(),
                key: 10.into()
            }
        );
        assert_eq!(
            plan.checks.as_slice(),
            [ExpectedCheck::Equals(&left, 10.into())]
        );
        let mut fallback = never_fallback;
        let mut predicate = compiler.predicate()(&plan.checks, &mut fallback);
        assert_eq!(
            predicate.evaluate(&[0.into(), 1.into()]),
            Ok(FlatVerdict::Holds)
        );
        assert_eq!(
            predicate.evaluate(&[1.into(), 0.into()]),
            Ok(FlatVerdict::Fails)
        );
    }
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Symbol)),
    );
    let checks = compiler.compile_checks(&[&condition], EmptySymbols::None);
    let values = [Scalar::Column(1.into(), 0.into(), CellKind::Symbol)];
    let projections = compiler.compile_projections(&values);
    let mut check_fallback = never_fallback;
    let mut value_fallback = never_fallback;
    let mut predicate = compiler.predicate()(&checks, &mut check_fallback);
    let mut read = compiler.projection()(&projections[0], &mut value_fallback);
    assert_eq!(
        predicate.evaluate(&[1.into(), 0.into()]),
        Ok(FlatVerdict::Holds)
    );
    assert_eq!(
        predicate.evaluate(&[0.into(), 0.into()]),
        Ok(FlatVerdict::Fails)
    );
    assert_eq!(read.evaluate(&[0.into(), 1.into()]), Ok(30.into()));
    assert_eq!(read.evaluate(&[1.into(), 0.into()]), Ok(20.into()));
    assert_eq!(
        predicate.evaluate(&[1.into()]),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(read.evaluate(&[1.into()]), Err(OperatorFault::MissingInput));
}
