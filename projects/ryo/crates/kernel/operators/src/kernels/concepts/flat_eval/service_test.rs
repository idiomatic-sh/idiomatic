//! Verify flat compiled predicates and projections match exact scalar and null semantics.
use super::interface::{FlatCompilerServicePort as _, FlatEvalServicePort};
use super::schema::{EmptySymbols, FlatCol, INLINE_FLAT, Instruction, Op, ScalarProgram};
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort as _;
use crate::compare::concepts::scalar_vm::interface::{
    RegisterMachineServicePort, ScalarVmServicePort as _,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::{AnswerBank, SourceColumns};
use crate::compare::types::{
    Comparator, LiteralWord, Membership, PredicateOutcome, Scalar, SymbolSet,
};
use crate::kernels::concepts::flat_eval::schema::SelectionFilter;

use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_worker::Context;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};
use std::cell::Cell;
use std::collections::BTreeMap;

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
/// Run the production VM with an isolated dictionary.
pub(crate) struct Native<'a, C>(pub(crate) &'a [SourceColumns<C>]);
impl<C: ColumnRead> RegisterMachineServicePort for Native<'_, C> {
    fn execute_program(
        &mut self,
        code: &ScalarProgram<'_>,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        let dictionaries = crate::kernel_fixture::symbols(Off);
        let dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut words = Context {
            dictionaries,
            dictionary,
            rendered: BTreeMap::new(),
            bytes: vec![],
        };
        let worker = crate::run_factory::native_evaluation(&Off);
        worker.evaluation()(&mut words).row_machine(&mut AnswerBank::default())(self.0)
            .execute_program(code, rows)
    }
}
pub(crate) struct Unused;
impl RegisterMachineServicePort for Unused {
    fn execute_program(
        &mut self,
        _code: &ScalarProgram<'_>,
        _rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        panic!("unexpected bytecode execution")
    }
}

/// Instrument successful program invocations at the binding boundary.
pub(crate) struct CountRuns<'a, E>(pub(crate) &'a Cell<usize>, pub(crate) E);
impl<E: RegisterMachineServicePort> RegisterMachineServicePort for CountRuns<'_, E> {
    fn execute_program(
        &mut self,
        code: &ScalarProgram<'_>,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        self.0.set(self.0.get() + 1);
        self.1.execute_program(code, rows)
    }
}

#[test]
fn file_columns_compile_to_typed_constants() {
    let term = Scalar::Column(3.into(), 9.into(), CellKind::File);
    let file = CellWord::from(41_u64);
    let code = ScalarProgram::from((&term, file));
    assert!(matches!(
        &*code,
        [Instruction { op: Op::Load(ScalarCell(CellKind::File, word)), .. }] if *word == file
    ));
}

#[test]
fn translated_reads_use_the_machine_sources_only_when_reached() {
    let worker = super::factory::new(Off);
    let columns = [SourceColumns(vec![SliceCol(&[17]), SliceCol(&[23])])];
    let compiler = open_compiler(&worker, &columns);
    let term = Scalar::Column(0.into(), 1.into(), CellKind::Number);
    let value = compiler.compile_value(&term);
    let other = [SourceColumns(vec![SliceCol(&[31]), SliceCol(&[43])])];
    let mut machine = Native(&other);
    assert_eq!(
        machine.execute_program(&value, &[0.into()]),
        Ok(ScalarCell(CellKind::Number, 43.into()))
    );
    let absent = [SourceColumns(Vec::<SliceCol<'_>>::new())];
    let mut missing = Native(&absent);
    assert_eq!(
        missing.execute_program(&value, &[0.into()]),
        Err(OperatorFault::MissingInput)
    );
    let skipped = Scalar::And(
        Box::new(Scalar::Value(CellKind::Flag, 0.into())),
        Box::new(term),
    );
    assert_eq!(
        missing.execute_program(&compiler.compile_value(&skipped), &[0.into()]),
        Ok(ScalarCell::from(false))
    );
}

#[test]
fn compiled_checks_cover_equalities_and_nulls() {
    let worker = super::factory::new(Off);
    let left_vals = [10_u64, 20, u64::MAX, (-5_i64).cast_unsigned()];
    let right_vals = [10_u64, 30, u64::MAX, 5];
    let columns = [SliceCol(&left_vals), SliceCol(&right_vals)];
    let col_slices = [SourceColumns(Vec::from(columns))];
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
        Native(&col_slices)
            .execute_program(&checks_col_eq, &[0.into()])
            .map(PredicateOutcome::from)
            .expect("row 0"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_col_eq, &[2.into()])
            .map(PredicateOutcome::from)
            .expect("null"),
        PredicateOutcome::Fails
    );

    let checks_col_ne = compiler.compile_checks(&[&col_ne_col]);
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_col_ne, &[0.into()])
            .map(PredicateOutcome::from)
            .expect("row 0"),
        PredicateOutcome::Fails
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_col_ne, &[1.into()])
            .map(PredicateOutcome::from)
            .expect("row 1"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_col_ne, &[2.into()])
            .map(PredicateOutcome::from)
            .expect("null"),
        PredicateOutcome::Holds
    );

    let checks_lit_eq = compiler.compile_checks(&[&eq_literal]);
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_lit_eq, &[1.into()])
            .map(PredicateOutcome::from)
            .expect("row 1"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_lit_eq, &[2.into()])
            .map(PredicateOutcome::from)
            .expect("null"),
        PredicateOutcome::Fails
    );

    let checks_lit_ne = compiler.compile_checks(&[&ne_literal]);
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_lit_ne, &[0.into()])
            .map(PredicateOutcome::from)
            .expect("row 0"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_lit_ne, &[2.into()])
            .map(PredicateOutcome::from)
            .expect("null"),
        PredicateOutcome::Fails
    );
}

#[test]
fn compiled_checks_cover_member_sets() {
    let worker = super::factory::new(Off);
    let left_vals = [10_u64, 20, u64::MAX, 30];
    let columns = [SliceCol(&left_vals)];
    let col_slices = [SourceColumns(Vec::from(columns))];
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
        Native(&col_slices)
            .execute_program(&compiler.compile_checks(&[&in_set]), &[0.into()])
            .map(PredicateOutcome::from)
            .expect("in row 0"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&compiler.compile_checks(&[&not_in_set]), &[2.into()])
            .map(PredicateOutcome::from)
            .expect("not in null"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&compiler.compile_checks(&[&not_eq_set]), &[2.into()])
            .map(PredicateOutcome::from)
            .expect("not eq null"),
        PredicateOutcome::Fails
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&compiler.compile_checks(&[&not_eq_set]), &[3.into()])
            .map(PredicateOutcome::from)
            .expect("not eq present"),
        PredicateOutcome::Holds
    );
}

#[test]
fn compiled_checks_cover_orderings_and_constants() {
    let worker = super::factory::new(Off);
    let left_vals = [10_u64, 20, u64::MAX, (-5_i64).cast_unsigned()];
    let right_vals = [10_u64, 30, u64::MAX, 5];
    let columns = [SliceCol(&left_vals), SliceCol(&right_vals)];
    let col_slices = [SourceColumns(Vec::from(columns))];
    let compiler = open_compiler(&worker, &col_slices);

    let always_true = Scalar::Value(CellKind::Flag, 1.into());
    let always_false = Scalar::Value(CellKind::Flag, 0.into());
    assert!(compiler.compile_checks(&[&always_true]).is_empty());
    let false_checks = compiler.compile_checks(&[&always_false]);
    assert!(matches!(
        &*false_checks,
        [Instruction {
            op: Op::Load(_),
            ..
        }]
    ));
    assert_eq!(
        Native(&col_slices)
            .execute_program(&false_checks, &[0.into()])
            .map(PredicateOutcome::from)
            .expect("false"),
        PredicateOutcome::Fails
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
        Native(&col_slices)
            .execute_program(&checks_signed, &[3.into()])
            .map(PredicateOutcome::from)
            .expect("neg"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_signed, &[0.into()])
            .map(PredicateOutcome::from)
            .expect("pos"),
        PredicateOutcome::Fails
    );

    let checks_unsigned = compiler.compile_checks(&[&unsigned_gt]);
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_unsigned, &[1.into()])
            .map(PredicateOutcome::from)
            .expect("gt"),
        PredicateOutcome::Holds
    );
    assert_eq!(
        Native(&col_slices)
            .execute_program(&checks_unsigned, &[0.into()])
            .map(PredicateOutcome::from)
            .expect("not gt"),
        PredicateOutcome::Fails
    );
}

#[test]
fn compiled_projections_preserve_values_and_propagate_faults() {
    let col = [SliceCol(&[10, 20])];
    let columns = [SourceColumns(Vec::from(col))];
    let proj_exprs = vec![
        Scalar::Column(0.into(), 0.into(), CellKind::Node),
        Scalar::Value(CellKind::Number, 42.into()),
    ];
    let kit = Recorder::default();
    let recorded = super::factory::new(kit.clone());
    let kernels = open_compiler(&recorded, &columns);
    let projs_buf = kernels.compile_projections(&proj_exprs);
    let projs = &*projs_buf;
    assert!(projs.len() > 1_usize);
    assert!(matches!(projs[0][0].op, Op::Read(..)));
    assert!(matches!(projs[1][0].op, Op::Load(_)));
    assert_eq!(
        u64::from(
            Native(&columns)
                .execute_program(&projs[0], &[1.into()])
                .map(|cell| cell.1)
                .expect("col")
        ),
        20
    );
    assert_eq!(
        u64::from(
            Native(&columns)
                .execute_program(&projs[1], &[1.into()])
                .map(|cell| cell.1)
                .expect("val")
        ),
        42
    );
    assert_eq!(
        Native(&columns)
            .execute_program(&projs[0], &[])
            .map(|cell| cell.1),
        Err(OperatorFault::MissingInput)
    );
    let machine = [Scalar::Column(4.into(), 0.into(), CellKind::Node)];
    let invalid = kernels.compile_projections(&machine);
    assert!(matches!(invalid[0][0].op, Op::Missing));
    assert_eq!(
        Native(&columns)
            .execute_program(&invalid[0], &[0.into()])
            .map(|cell| cell.1),
        Err(OperatorFault::MissingInput)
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

#[test]
fn bucket_elision_preserves_the_compiler_loan_and_borrowed_slice() {
    check(&super::factory::new(ScanRecorder {
        scope: "flat compiler",
        events: Recorder::default(),
    }));
}

fn check<W>(worker: &W)
where
    W: FlatEvalServicePort<Kit = ScanRecorder>,
{
    assert_eq!(worker.observer().scope, "flat compiler");
    let words = [10_u64, 20].map(CellWord::from);
    let cols = [DirectCol(&words)];
    let columns = [SourceColumns(Vec::from(cols))];
    let compiler = W::Compiler::from((worker, columns.as_slice()));
    let select = selection();
    let bucket = compiler.plan_select_scan(
        SelectionFilter::from((&select, 1_usize.into(), Some(0.into()), EmptySymbols::None)).0,
    );
    assert!(matches!(bucket.candidates, Candidates::All));
    assert!(bucket.checks.is_empty());
    let full = compiler.plan_select_scan(
        SelectionFilter::from((&select, 1_usize.into(), None, EmptySymbols::None)).0,
    );
    assert_eq!(full.candidates, &select.candidates);
    let value = compiler.compile_value(&select.values[0]);
    let checks = compiler.compile_checks(&[&select.condition]);
    for (row, expected) in [(0, true), (1, false)] {
        let rows = [RowNumber::from(row)];
        for program in [&checks, &full.checks] {
            assert_eq!(
                Native(&columns).execute_program(program, &rows),
                Ok(ScalarCell::from(expected))
            );
        }
    }
    assert_eq!(
        Native(&columns).execute_program(&value, &[1.into()]),
        Ok(ScalarCell(CellKind::Symbol, 20.into()))
    );
    let projs = compiler.compile_projections(&select.values);
    assert_eq!(projs.len(), 2);
    for instr in [&full.checks[0], &projs[0][0]] {
        let Op::Read(_, FlatCol::Slice(slice), _) = instr.op else {
            panic!("expected direct column")
        };
        assert!(std::ptr::eq(slice, words.as_slice()));
    }
    assert_eq!(
        Native(&columns)
            .execute_program(&projs[1], &[0.into()])
            .map(|cell| cell.1),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        worker.observer().events,
        Calls(
            "ryo_operators::kernels::concepts::flat_eval::service::compile_projections",
            1
        )
    );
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

#[test]
fn bucket_exemption_does_not_cross_inputs_or_columns() {
    let left = [10_u64, 20].map(CellWord::from);
    let right = [20_u64, 30].map(CellWord::from);
    let left_col = [DirectCol(&left)];
    let right_col = [DirectCol(&right)];
    let columns = [
        SourceColumns(Vec::from(left_col)),
        SourceColumns(Vec::from(right_col)),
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

        let mut machine = Native(&columns);

        assert_eq!(
            machine
                .execute_program(&plan.checks, &[0.into(), 1.into()])
                .map(PredicateOutcome::from),
            Ok(PredicateOutcome::Holds)
        );
        assert_eq!(
            machine
                .execute_program(&plan.checks, &[1.into(), 0.into()])
                .map(PredicateOutcome::from),
            Ok(PredicateOutcome::Fails)
        );
    }
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Symbol)),
    );
    let checks = compiler.compile_checks(&[&condition]);
    let values = [Scalar::Column(1.into(), 0.into(), CellKind::Symbol)];
    let projections = compiler.compile_projections(&values);
    let mut check_machine = Native(&columns);
    let mut value_machine = Native(&columns);

    assert_eq!(
        check_machine
            .execute_program(&checks, &[1.into(), 0.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Holds)
    );
    assert_eq!(
        check_machine
            .execute_program(&checks, &[0.into(), 0.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    );
    assert_eq!(
        value_machine
            .execute_program(&projections[0], &[0.into(), 1.into()])
            .map(|cell| cell.1),
        Ok(30.into())
    );
    assert_eq!(
        value_machine
            .execute_program(&projections[0], &[1.into(), 0.into()])
            .map(|cell| cell.1),
        Ok(20.into())
    );
    assert_eq!(
        check_machine
            .execute_program(&checks, &[1.into()])
            .map(PredicateOutcome::from),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        value_machine
            .execute_program(&projections[0], &[1.into()])
            .map(|cell| cell.1),
        Err(OperatorFault::MissingInput)
    );
}

#[test]
fn wide_predicates_spill_and_retain_projection_order() {
    let wide_width = INLINE_FLAT + 2_usize;
    let words = (100_u64..).take(wide_width).collect::<Vec<_>>();
    let slices = [SourceColumns(
        words
            .iter()
            .map(|word| SliceCol(std::slice::from_ref(word)))
            .collect(),
    )];
    let pred_count = wide_width;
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
    let worker = super::factory::new(Off);
    let compiler = open_compiler(&worker, &slices);
    let bound_checks = compiler.compile_checks(&[&condition]);
    assert!(bound_checks.len() > INLINE_FLAT);
    let mut machine = Native(&slices);
    assert_eq!(
        machine
            .execute_program(&bound_checks, &[0.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Holds)
    );
    let bound_projs = compiler.compile_projections(&values);
    assert_eq!(bound_projs.len(), wide_width);
    assert_eq!(
        machine
            .execute_program(&bound_projs[9], &[0.into()])
            .map(|cell| cell.1),
        Ok(109_u64.into())
    );
}

#[test]
fn compiled_branch_bytecode_handles_or_not_flag_null_and_member() {
    let worker = super::factory::new(Off);
    let syms = [10_u64, 20, 30, u64::MAX];
    let flags = [0_u64, 1, 1, 1];
    let columns = [SliceCol(&syms), SliceCol(&flags)];
    let slices = [SourceColumns(Vec::from(columns))];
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
    let mut fb1 = Native(&slices);

    assert_eq!(
        fb1.execute_program(&checks, &[0.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    ); // 10, flag=0 -> fails NOT
    assert_eq!(
        fb1.execute_program(&checks, &[1.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Holds)
    ); // 20, flag=1 -> holds
    assert_eq!(
        fb1.execute_program(&checks, &[2.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    ); // 30, flag=1 -> fails OR
    assert_eq!(
        fb1.execute_program(&checks, &[3.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    ); // null, flag=1 -> fails OR

    // Bare Flag column + Member Outside (admits null!)
    let flag_pred = Scalar::Column(0.into(), 1.into(), CellKind::Flag);
    let member_outside = Scalar::Member(
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        vec![
            Scalar::Value(CellKind::Number, 10.into()),
            Scalar::Value(CellKind::Number, 20.into()),
        ],
        Membership::Outside,
    );
    let checks2 = compiler.compile_checks(&[&flag_pred, &member_outside]);
    let mut fb2 = Native(&slices);

    assert_eq!(
        fb2.execute_program(&checks2, &[0.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    ); // flag=0
    assert_eq!(
        fb2.execute_program(&checks2, &[1.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    ); // 20 in excluded set
    assert_eq!(
        fb2.execute_program(&checks2, &[2.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Holds)
    ); // flag=1, 30 outside
    assert_eq!(
        fb2.execute_program(&checks2, &[3.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Holds)
    ); // flag=1, null outside

    // Null literal compare always fails
    let cmp_null = Scalar::Compare(
        Comparator::NotEqual,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, u64::MAX.into())),
    );
    let checks3 = compiler.compile_checks(&[&cmp_null]);
    let mut fb3 = Native(&slices);

    assert_eq!(
        fb3.execute_program(&checks3, &[0.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    );
    assert_eq!(
        fb3.execute_program(&checks3, &[3.into()])
            .map(PredicateOutcome::from),
        Ok(PredicateOutcome::Fails)
    );
}
