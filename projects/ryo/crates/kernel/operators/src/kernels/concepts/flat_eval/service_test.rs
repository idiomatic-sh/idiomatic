//! Verify flat compiled predicates and projections match exact scalar and null semantics.
use super::interface::{FlatCompilerServicePort, FlatEvalServicePort};
use super::schema::{
    Check, CompiledChecksRequest, FlatCheck, FlatCol, FlatProj, FlatProjection, FlatVerdict,
    INLINE_FLAT, INLINE_TABLE_CURSORS, ProjectionSource, SelectScanPlan, SkipColumn, SkipPredicate,
    TableCursors,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Function, LiteralWord, Membership, Scalar, SymbolSet};
use crate::kernels::concepts::flat_eval::schema::SelectionFilter;
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, CompiledProjList, Multiplicity, SelectPlan, Selection, TaggedCheckSpec,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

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
pub(crate) fn open_compiler<'a, W, C>(worker: &'a W, columns: &'a [&'a [C]]) -> W::Compiler<'a, C>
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
    let columns = [SliceCol(&left_vals), SliceCol(&right_vals)];
    let col_slices = [columns.as_slice()];
    let compiler = open_compiler(&worker, &col_slices);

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

    let checks_col_eq = compiler.compile_checks(&[&col_eq_col]);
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

    let checks_col_ne = compiler.compile_checks(&[&col_ne_col]);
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

    let checks_lit_eq = compiler.compile_checks(&[&eq_literal]);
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

    let checks_lit_ne = compiler.compile_checks(&[&ne_literal]);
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
    let columns = [SliceCol(&left_vals)];
    let col_slices = [columns.as_slice()];
    let compiler = open_compiler(&worker, &col_slices);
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
        compiler.predicate()(&compiler.compile_checks(&[&in_set]), &mut never_fallback)
            .evaluate(&[0.into()])
            .expect("in row 0"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(
            &compiler.compile_checks(&[&not_in_set]),
            &mut never_fallback
        )
        .evaluate(&[2.into()])
        .expect("not in null"),
        FlatVerdict::Holds
    );
    assert_eq!(
        compiler.predicate()(
            &compiler.compile_checks(&[&not_eq_set]),
            &mut never_fallback
        )
        .evaluate(&[2.into()])
        .expect("not eq null"),
        FlatVerdict::Fails
    );
    assert_eq!(
        compiler.predicate()(
            &compiler.compile_checks(&[&not_eq_set]),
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
    let columns = [SliceCol(&left_vals), SliceCol(&right_vals)];
    let col_slices = [columns.as_slice()];
    let compiler = open_compiler(&worker, &col_slices);

    let always_true = Scalar::Value(CellKind::Flag, 1.into());
    let always_false = Scalar::Value(CellKind::Flag, 0.into());
    assert!(compiler.compile_checks(&[&always_true]).is_empty());
    let false_checks = compiler.compile_checks(&[&always_false]);
    assert!(matches!(
        &*false_checks,
        [FlatCheck {
            op: Check::AlwaysFails,
            ..
        }]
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

    let checks_signed = compiler.compile_checks(&[&signed_lt, &signed_neg]);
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

    let checks_unsigned = compiler.compile_checks(&[&unsigned_gt]);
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
    let col = [SliceCol(&[10, 20])];
    let columns = [col.as_slice()];
    let proj_exprs = vec![
        Scalar::Column(0.into(), 0.into(), CellKind::Node),
        Scalar::Value(CellKind::Number, 42.into()),
    ];
    let kit = Recorder::default();
    let recorded = super::factory::new(kit.clone());
    let kernels = open_compiler(&recorded, &columns);
    let projs_buf = kernels.compile_projections(ProjectionSource::Dynamic(&proj_exprs));
    let projs = &*projs_buf;
    assert!(projs.len() > 1_usize);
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
    let invalid = kernels.compile_projections(ProjectionSource::Dynamic(&fallback));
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
        match (&self.op, other) {
            (
                Check::EqCK {
                    src,
                    col: FlatCol::Slice(words),
                    val,
                },
                ExpectedCheck::Equals(expected, key),
            ) => usize::from(*src) == 0 && words == expected && val == key,
            (Check::ScalarText(term), ExpectedCheck::Fallback(expected)) => {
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
        self.candidates == &other.candidates && &*self.checks == other.checks
    }
}

fn check<W>(service: &W)
where
    W: FlatEvalServicePort<Kit = ScanRecorder>,
{
    assert_eq!(service.observer().scope, "flat compiler");
    let source = [10_u64, 20, 10].map(CellWord::from);
    let col = [DirectCol(&source)];
    let columns = [col.as_slice()];
    let selection = selection();
    let one = 1_usize.into();
    let full = SelectionFilter::from((&selection, one, None)).0;
    let bucketed = SelectionFilter::from((&selection, one, Some(0.into()))).0;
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
        W::Compiler::from((service, columns.as_slice())).plan_select_scan(full),
        direct
    );
    assert_eq!(
        W::Compiler::from((service, columns.as_slice())).plan_select_scan(bucketed),
        bucket
    );
    let yes = Scalar::Value(CellKind::Flag, 1.into());
    let no = Scalar::Value(CellKind::Flag, 0.into());
    let rejects = [ExpectedCheck::Reject];
    assert_eq!(
        &*W::Compiler::from((service, columns.as_slice())).compile_checks(&[&yes, &no]),
        rejects
    );
    assert_eq!(
        &*W::Compiler::from((service, columns.as_slice()))
            .compile_checks(&[&selection.condition, &yes]),
        equality
    );
    let outputs = [
        ExpectedProjection::FirstColumn(&symbols),
        ExpectedProjection::Fallback(&selection.values[1]),
    ];
    assert_eq!(
        &*W::Compiler::from((service, columns.as_slice()))
            .compile_projections(ProjectionSource::Dynamic(&selection.values)),
        outputs
    );
    let values = [Scalar::Value(CellKind::Number, 43.into())];
    let constant = [ExpectedProjection::Literal(43.into())];
    assert_eq!(
        &*W::Compiler::from((service, columns.as_slice()))
            .compile_projections(ProjectionSource::Dynamic(&values)),
        constant
    );
    check_compiler(&W::Compiler::from((service, columns.as_slice())));
}

#[test]
fn the_plan_checks_and_projections_borrow_the_original_column() {
    let worker = super::factory::new(Off);
    let symbols = [10_u64, 20, 10].map(CellWord::from);
    let col = [DirectCol(&symbols)];
    let columns = [col.as_slice()];
    let service = open_compiler(&worker, &columns);
    let selection = selection();
    let plan =
        service.plan_select_scan(SelectionFilter::from((&selection, 1_usize.into(), None)).0);
    let checks = service.compile_checks(&[&selection.condition]);
    let projections = service.compile_projections(ProjectionSource::Dynamic(&selection.values));
    for compiled in [&*plan.checks, &*checks] {
        let [
            FlatCheck {
                op:
                    Check::EqCK {
                        col: FlatCol::Slice(words),
                        ..
                    },
                ..
            },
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
        plan: Arc::default(),
    }
}

fn check_compiler<'a>(service: &impl FlatCompilerServicePort<'a, DirectCol<'a>>) {
    let selection = selection();
    let one = 1_usize.into();
    let full = SelectionFilter::from((&selection, one, None)).0;
    let bucketed = SelectionFilter::from((&selection, one, Some(0.into()))).0;
    let symbols = [10_u64, 20, 10].map(CellWord::from);
    let direct = service.plan_select_scan(full);
    let bucket = service.plan_select_scan(bucketed);
    let residual = Scalar::Call(
        Function::StartsWith,
        vec![
            Scalar::Column(0.into(), 0.into(), CellKind::Symbol),
            Scalar::Value(CellKind::Symbol, 10.into()),
        ],
    );
    let expected = [
        ExpectedCheck::Equals(&symbols, 10.into()),
        ExpectedCheck::Fallback(&residual),
    ];
    let checks = service.compile_checks(&[&selection.condition, &residual]);
    assert_eq!(&*checks, expected);
    let mut calls = Vec::new();
    let mut fallback = |term: &Scalar, rows: &[RowNumber]| {
        calls.push(u32::from(rows[0]));
        if matches!(term, Scalar::Column(_, _, CellKind::Number)) {
            Ok(ScalarCell(CellKind::Number, 92.into()))
        } else if matches!(term, Scalar::Call(Function::StartsWith, _)) {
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
    let projs_buf = service.compile_projections(ProjectionSource::Dynamic(&selection.values));
    let projs = &*projs_buf;
    assert!(projs.len() > 1_usize);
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
    let rejected = service.compile_checks(&[&unknown[0]]);
    let missing = service.compile_projections(ProjectionSource::Dynamic(&unknown));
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
    let left_col = [DirectCol(&left)];
    let right_col = [DirectCol(&right)];
    let columns = [left_col.as_slice(), right_col.as_slice()];
    let worker = super::factory::new(Off);
    let compiler = open_compiler(&worker, &columns);
    let select = selection();
    for (sources, bucket) in [(1_usize, 1_u32), (2, 0)] {
        let plan = compiler.plan_select_scan(
            SelectionFilter::from((&select, sources.into(), Some(bucket.into()))).0,
        );
        assert_eq!(
            plan.candidates,
            &Candidates::Literal {
                column: 0.into(),
                key: 10.into()
            }
        );
        assert_eq!(&*plan.checks, [ExpectedCheck::Equals(&left, 10.into())]);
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
    let checks = compiler.compile_checks(&[&condition]);
    let values = [Scalar::Column(1.into(), 0.into(), CellKind::Symbol)];
    let projections = compiler.compile_projections(ProjectionSource::Dynamic(&values));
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

#[test]
fn table_cursors_and_flat_buffers_handle_inline_and_wide_arity_fallbacks() {
    // 1) Empty, narrow inline (8), and wide heap fallback (10 > INLINE_TABLE_CURSORS) TableCursors.
    let empty_shape = test_dispatch::numeric_shape(0);
    let empty_table = TestTable::from_rows(&empty_shape, &[]);
    let empty_reader = empty_table.reader();
    let empty_cursors = empty_reader.table_cursors().expect("empty cursors");
    assert!(matches!(empty_cursors, TableCursors::Empty));
    assert!(empty_cursors.as_ref().is_empty());

    let narrow_shape = test_dispatch::numeric_shape(INLINE_TABLE_CURSORS);
    let narrow_row: Vec<u64> = (10_u64..18_u64).collect();
    let narrow_table = TestTable::from_rows(&narrow_shape, &[narrow_row.as_slice()]);
    let narrow_reader = narrow_table.reader();
    let narrow_cursors = narrow_reader.table_cursors().expect("narrow cursors");
    assert!(matches!(narrow_cursors, TableCursors::Inline { .. }));
    assert_eq!(narrow_cursors.as_ref().len(), INLINE_TABLE_CURSORS);
    assert_eq!(narrow_cursors.as_ref()[7].at(0.into()), 17_u64.into());

    let wide_width = INLINE_FLAT + 2_usize;
    let wide_shape = test_dispatch::numeric_shape(wide_width);
    let wide_row: Vec<u64> =
        (100_u64..(100_u64 + u64::try_from(wide_width).expect("fits u64"))).collect();
    let wide_table = TestTable::from_rows(&wide_shape, &[wide_row.as_slice()]);
    let wide_reader = wide_table.reader();
    let wide_cursors = wide_reader.table_cursors().expect("wide cursors");
    assert!(matches!(wide_cursors, TableCursors::Wide(_)));
    assert_eq!(wide_cursors.as_ref().len(), wide_width);
    assert_eq!(wide_cursors.as_ref()[9].at(0.into()), 109_u64.into());

    // 2) Compiled SelectPlan with wide predicates (> INLINE_FLAT) and wide projections (> INLINE_FLAT).
    let pred_count = INLINE_FLAT + 2_usize;
    let mut condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, 100_u64.into())),
    );
    for col in 1_u32..u32::try_from(pred_count).expect("fits u32") {
        let next = Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), col.into(), CellKind::Number)),
            Box::new(Scalar::Value(
                CellKind::Number,
                (100_u64 + u64::from(col)).into(),
            )),
        );
        condition = Scalar::And(Box::new(condition), Box::new(next));
    }
    let values: Vec<Scalar> = (0_u32..u32::try_from(wide_width).expect("fits u32"))
        .map(|col| Scalar::Column(0.into(), col.into(), CellKind::Number))
        .collect();
    let plan = SelectPlan::from((
        &condition,
        values.as_slice(),
        &Candidates::All,
        Multiplicity::All,
    ));
    assert!(matches!(plan.proj_specs, Some(CompiledProjList::Wide(_))));
    assert_eq!(plan.has_band_ineq, Presence::Absent);

    let worker = super::factory::new(Off);
    let slices = [wide_cursors.as_ref()];
    let compiler = open_compiler(&worker, &slices);
    let specs =
        Option::<&[TaggedCheckSpec]>::from(&plan.single_checks).expect("compiled single checks");
    assert_eq!(specs.len(), pred_count);
    let bound_checks = compiler.bind_checks(CompiledChecksRequest::Tagged {
        specs,
        skip_bucket: SkipColumn::None,
        skip_pred: SkipPredicate::None,
        root: &condition,
    });
    assert_eq!(bound_checks.len(), pred_count);
    let mut fallback = never_fallback;
    assert_eq!(
        compiler.predicate()(&bound_checks, &mut fallback).evaluate(&[0.into()]),
        Ok(FlatVerdict::Holds)
    );
    let proj_specs = plan
        .proj_specs
        .as_ref()
        .expect("compiled projections")
        .as_ref();
    let bound_projs = compiler.compile_projections(ProjectionSource::Precompiled {
        values: &values,
        specs: proj_specs,
    });
    assert_eq!(bound_projs.len(), wide_width);
    assert_eq!(
        compiler.projection()(&bound_projs[9], &mut fallback).evaluate(&[0.into()]),
        Ok(109_u64.into())
    );
}

#[test]
fn compiled_branch_bytecode_handles_or_not_flag_null_and_member_without_fallback() {
    let worker = super::factory::new(Off);
    let syms = [10_u64, 20, 30, u64::MAX];
    let flags = [0_u64, 1, 1, 1];
    let columns = [SliceCol(&syms), SliceCol(&flags)];
    let slices = [columns.as_slice()];
    let compiler = open_compiler(&worker, &slices);

    // (col0 == 10 OR col0 == 20) AND NOT (col1 == 0)
    let expr = Scalar::And(
        Box::new(Scalar::Or(
            Box::new(Scalar::Compare(
                Comparator::Equal,
                Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
                Box::new(Scalar::Value(CellKind::Symbol, 10.into())),
            )),
            Box::new(Scalar::Compare(
                Comparator::Equal,
                Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
                Box::new(Scalar::Value(CellKind::Symbol, 20.into())),
            )),
        )),
        Box::new(Scalar::Not(Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Flag)),
            Box::new(Scalar::Value(CellKind::Flag, 0.into())),
        )))),
    );
    let checks = compiler.compile_checks(&[&expr]);
    let mut fb1 = never_fallback;
    let mut gate = compiler.predicate()(&checks, &mut fb1);
    assert_eq!(gate.evaluate(&[0.into()]), Ok(FlatVerdict::Fails)); // 10, flag=0 -> fails NOT
    assert_eq!(gate.evaluate(&[1.into()]), Ok(FlatVerdict::Holds)); // 20, flag=1 -> holds
    assert_eq!(gate.evaluate(&[2.into()]), Ok(FlatVerdict::Fails)); // 30, flag=1 -> fails OR
    assert_eq!(gate.evaluate(&[3.into()]), Ok(FlatVerdict::Fails)); // null, flag=1 -> fails OR

    // Bare Flag column + Member Outside (admits null!)
    let flag_pred = Scalar::Column(0.into(), 1.into(), CellKind::Flag);
    let member_outside = Scalar::Member(
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        vec![
            Scalar::Value(CellKind::Symbol, 10.into()),
            Scalar::Value(CellKind::Symbol, 20.into()),
        ],
        Membership::Outside,
    );
    let checks2 = compiler.compile_checks(&[&flag_pred, &member_outside]);
    let mut fb2 = never_fallback;
    let mut gate2 = compiler.predicate()(&checks2, &mut fb2);
    assert_eq!(gate2.evaluate(&[0.into()]), Ok(FlatVerdict::Fails)); // flag=0
    assert_eq!(gate2.evaluate(&[1.into()]), Ok(FlatVerdict::Fails)); // 20 in excluded set
    assert_eq!(gate2.evaluate(&[2.into()]), Ok(FlatVerdict::Holds)); // flag=1, 30 outside
    assert_eq!(gate2.evaluate(&[3.into()]), Ok(FlatVerdict::Holds)); // flag=1, null outside

    // Null literal compare always fails without fallback
    let cmp_null = Scalar::Compare(
        Comparator::NotEqual,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, u64::MAX.into())),
    );
    let checks3 = compiler.compile_checks(&[&cmp_null]);
    let mut fb3 = never_fallback;
    let mut gate3 = compiler.predicate()(&checks3, &mut fb3);
    assert_eq!(gate3.evaluate(&[0.into()]), Ok(FlatVerdict::Fails));
    assert_eq!(gate3.evaluate(&[3.into()]), Ok(FlatVerdict::Fails));
}
