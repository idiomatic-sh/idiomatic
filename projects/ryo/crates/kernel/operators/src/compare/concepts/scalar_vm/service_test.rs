//! Check the scanner's active dictionary and independently known outcomes.
use super::interface::{RegisterMachineServicePort as _, ScalarVmServicePort};
use super::service::ScalarVmService;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::compare::schema::FileDecision;
use crate::compare::schema::ScalarCell;
use crate::compare::types::SourceColumns;
use crate::compare::types::{
    AnswerBank, AnswerPages, AnswerScope, AnswerSlot, BoundComparison, Comparator, Membership,
    Scalar,
};
use crate::kernels::concepts::flat_eval;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort as _;
use crate::kernels::concepts::flat_eval::service_test as flat_tests;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::InvalidPatternFault;
use crate::operator_catalog::errors::OperatorFault::WrongBinding;
use crate::run::service_test::Calls;
use crate::run::service_test::ScanRecorder;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_match::interface::ScalarMatchServicePort as _;
use crate::scalar_selection::service_test::Remap;
use crate::test_tables::{TestCursor, TestTable};
use crate::test_worker::Context;
use crate::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::PredicateOutcome, operator_catalog::errors::OperatorFault,
    scalar_selection::interface::ScalarSelectionServicePort,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;

mod values;
mod worker;

struct Selected<'a, F>(&'a F);

impl<F: ScalarSelectionServicePort> ScalarSelectionServicePort for Selected<'_, F> {
    fn select(&self, function: Function) -> Function {
        self.0.select(function)
    }
}

/// Exercise private cell operations through the native worker's production session.
/// Alternate workers only owe the public evaluator contract.
pub(in crate::compare) struct CellWorker<'a, B: ObservationServicePort + ScalarBindingsServicePort>
{
    worker: ScalarVmService<B::Kit, Selected<'a, B::Selection>>,
    binder: &'a B,
}
impl<'a, B> From<&'a B> for CellWorker<'a, B>
where
    B: ObservationServicePort + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>,
{
    fn from(binder: &'a B) -> Self {
        Self {
            worker: ScalarVmService::new(
                binder.operation_observer().clone(),
                Selected(binder.selected_functions()),
            ),
            binder,
        }
    }
}
impl<B> CellWorker<'_, B>
where
    B: ObservationServicePort
        + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
        + ExpressionBindingServicePort,
{
    pub(in crate::compare) fn loan<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarVmServicePort + ScalarValuesServicePort + 'a {
        session(&self.worker, self.binder, words)
    }
}

/// Open a file through whichever implementation the worker selected.
fn session<'a, S, B, W>(worker: &'a S, binder: &'a B, words: &'a mut W) -> S::Session<'a, B, W>
where
    S: ScalarWorkerServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
{
    S::Session::from((worker.scalar_policy(), words, binder))
}

#[test]
fn evaluation_uses_the_borrowed_worker_dictionary_and_file_path() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let mixed = dictionaries.intern(&mut dictionary, b"Django/Input.py".as_slice().into());
    let path = dictionaries.intern(&mut dictionary, b"django/input.py".as_slice().into());
    assert_ne!(mixed, path);
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let service = crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off);
    let compiled = service
        .bind(Function::StartsWith, b"django/".as_slice().into())
        .expect("valid prefix");
    let kit = Recorder::default();
    let worker = super::factory::new(kit.clone(), Remap(Function::StartsWith, Function::EndsWith));
    check(
        &worker,
        &service,
        &mut words,
        &compiled,
        ScalarCell(CellKind::Symbol, u64::from(u32::from(mixed)).into()),
        ScalarCell(CellKind::Symbol, u64::from(u32::from(path)).into()),
    );
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::compare::collections::functions::lower::item::write",
            2
        )
    );
}

// A rejection identifies the exact authored expression, even for equal conjuncts.
impl PartialEq for FileDecision<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Proceed, Self::Proceed) => true,
            (Self::Rejected(left), Self::Rejected(right)) => std::ptr::eq(*left, *right),
            (Self::Proceed, Self::Rejected(_)) | (Self::Rejected(_), Self::Proceed) => false,
        }
    }
}

fn check<S>(
    worker: &S,
    binder: &impl ExpressionBindingServicePort,
    words: &mut impl ScalarWordsServicePort,
    predicate: &BoundComparison,
    mixed: ScalarCell,
    path: ScalarCell,
) where
    S: ScalarWorkerServicePort<Selection = Remap, Kit = Recorder>,
{
    const LOWER: &str = "ryo_operators::compare::collections::functions::lower::item::write";
    let mut service = S::Session::from((worker.scalar_policy(), words, binder));
    assert!(std::ptr::eq(
        service.selected_functions(),
        worker.selected_functions()
    ));
    assert_eq!(
        service.selected_functions(),
        &Remap(Function::StartsWith, Function::EndsWith)
    );
    assert_eq!(
        service.selected_functions().select(Function::StartsWith),
        Function::EndsWith
    );
    assert!(std::ptr::eq(
        service.operation_observer(),
        worker.operation_observer()
    ));
    let file = ScalarCell(CellKind::File, 1_u64.into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let high = ScalarCell(CellKind::Number, 7_u64.into());
    let file_word = file.1;
    assert_eq!(
        service.matched(file.0, file_word, predicate),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.matched(mixed.0, mixed.1, predicate),
        PredicateOutcome::Fails
    );
    assert_eq!(
        service.matched(file.0, file_word, predicate),
        PredicateOutcome::Holds
    );
    // The same raw word as a number has no file prefix.
    assert_eq!(
        service.matched(CellKind::Number, file_word, predicate),
        PredicateOutcome::Fails
    );
    assert_eq!(service.operation_observer(), &Calls(LOWER, 0));
    let lower =
        |cell: ScalarCell| Scalar::Call(Function::Lower, vec![Scalar::Value(cell.0, cell.1)]);
    assert_eq!(service.run_file(&lower(mixed), file.1), Ok(path));
    assert_eq!(service.run_file(&lower(file), file.1), Ok(path));
    assert_eq!(service.operation_observer(), &Calls(LOWER, 2));
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    let bad = Scalar::Call(Function::StartsWith, vec![]);
    assert_eq!(service.run_file(&one, file.1), Ok(low));
    assert_eq!(service.run_file(&bad, file.1), Err(WrongBinding));
    assert_eq!(service.run_file(&one, file.1), Ok(low));
    let domain = FileDomain::General;
    let value = |cell: ScalarCell| Box::new(Scalar::Value(cell.0, cell.1));
    let passing = Scalar::Compare(Comparator::Less, value(low), value(high));
    let rejected = || Scalar::Compare(Comparator::Less, value(high), value(low));
    let failing = rejected();
    let proceed = FileDecision::Proceed;
    let reject = FileDecision::Rejected(&failing);
    assert_eq!(service.file_rejection(&passing, file_word, domain), proceed);
    assert_eq!(service.file_rejection(&failing, file_word, domain), reject);
    assert_eq!(service.file_rejection(&passing, file_word, domain), proceed);
    check_conjuncts(&mut service, passing, rejected, file);
    let mut bank = AnswerBank::default();
    let columns: &[SourceColumns<TestCursor<'_>>] = &[];
    let flat = flat_eval::factory::new(Off);
    let compiler = flat_tests::open_compiler(&flat, columns);
    assert_eq!(
        service.row_machine(&mut bank)(columns)
            .execute_program(&compiler.compile_value(&seven), &[]),
        Ok(high)
    );
    assert_eq!(
        service.row_machine(&mut bank)(columns).execute_program(&compiler.compile_value(&bad), &[]),
        Err(WrongBinding)
    );
    assert_eq!(
        service.row_machine(&mut bank)(columns)
            .execute_program(&compiler.compile_value(&seven), &[]),
        Ok(high)
    );
    check_source_rows(&mut service, &mut bank, seven, high, low);
}

fn check_source_rows(
    service: &mut impl ScalarVmServicePort,
    bank: &mut AnswerBank,
    seven: Scalar,
    high: ScalarCell,
    low: ScalarCell,
) {
    let input = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[1], &[7]]);
    let table = input.reader();
    let sources = [SourceColumns(vec![table.column(0.into())])];
    let column = Scalar::Column(0.into(), 0.into(), CellKind::Number);
    let row_test = Scalar::Compare(
        Comparator::Less,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(seven),
    );
    assert_eq!(
        service.file_rejection(&row_test, high.1, FileDomain::SingleFileClean),
        FileDecision::Proceed
    );
    // A file-only comparison can reject early only when every row has this file.
    let path_column = || Box::new(Scalar::Column(0.into(), 0.into(), CellKind::File));
    let different = Scalar::Compare(Comparator::NotEqual, path_column(), path_column());
    let general = FileDomain::General;
    let clean = FileDomain::SingleFileClean;
    let word = 1_u64.into();
    assert_eq!(
        service.file_rejection(&different, word, general),
        FileDecision::Proceed
    );
    assert_eq!(
        service.file_rejection(&different, word, clean),
        FileDecision::Rejected(&different)
    );
    assert_eq!(
        service.file_rejection(&different, word, general),
        FileDecision::Proceed
    );
    let flat = flat_eval::factory::new(Off);
    let compiler = flat_tests::open_compiler(&flat, &sources);
    let mut rows = service.row_machine(bank)(&sources);
    let column = compiler.compile_value(&column);
    let row_test = compiler.compile_value(&row_test);
    assert_eq!(rows.execute_program(&column, &[1.into()]), Ok(high));
    assert_eq!(
        rows.execute_program(&column, &[]),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(rows.execute_program(&column, &[1.into()]), Ok(high));
    assert_eq!(
        rows.execute_program(&row_test, &[0.into()]),
        Ok(ScalarCell(CellKind::Flag, 1_u64.into()))
    );
    assert_eq!(
        rows.execute_program(&row_test, &[1.into()]),
        Ok(ScalarCell(CellKind::Flag, 0_u64.into()))
    );
    assert_eq!(rows.execute_program(&column, &[0.into()]), Ok(low));
}

fn check_conjuncts(
    service: &mut impl ScalarVmServicePort,
    passing: Scalar,
    rejected: impl Fn() -> Scalar,
    file: ScalarCell,
) {
    let domain = FileDomain::General;
    let reject = || Box::new(rejected());
    let filter = Scalar::And(Box::new(passing), reject());
    let Scalar::And(_, right) = &filter else {
        panic!("expected a conjunction")
    };
    assert_eq!(
        service.file_rejection(&filter, file.1, domain),
        FileDecision::Rejected(right)
    );
    let both = Scalar::And(reject(), reject());
    let Scalar::And(left, _) = &both else {
        panic!("expected a conjunction")
    };
    assert_eq!(
        service.file_rejection(&both, file.1, domain),
        FileDecision::Rejected(left)
    );
}

#[test]
fn file_gate_borrows_selection_and_recorder_from_the_active_worker() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let symbol = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let predicate = Scalar::Call(
        Function::StartsWith,
        vec![
            Scalar::Column(0.into(), 0.into(), CellKind::File),
            Scalar::Value(CellKind::Symbol, u64::from(u32::from(symbol)).into()),
        ],
    );
    let kit = Recorder::default();
    let worker = crate::compare::factory::new(
        crate::run_factory::evaluation(Remap(Function::StartsWith, Function::EndsWith), &kit),
        kit.clone(),
    );
    let ordinary = crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off);
    let domain = FileDomain::SingleFileClean;
    assert!(matches!(
        ordinary.evaluation()(&mut words).file_rejection(&predicate, 1_u64.into(), domain),
        FileDecision::Proceed
    ));
    let FileDecision::Rejected(failed) =
        worker.evaluation()(&mut words).file_rejection(&predicate, 1_u64.into(), domain)
    else {
        panic!("suffix rejects file")
    };
    assert!(std::ptr::eq(failed, &raw const predicate));
    let snapshot = kit.snapshot().expect("binding scopes close");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points
            .get("ryo_operators::compare::collections::functions::ends_with::item::bind")
            .map(|point| point.calls),
        Some(1)
    );
    assert!(
        !points.contains_key(
            "ryo_operators::compare::collections::functions::starts_with::item::bind"
        )
    );
}

/// A test binder that recognizes the operation but refuses this worker's literal.
struct RejectPrefix(Cell<usize>);

impl ExpressionBindingServicePort for RejectPrefix {
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        assert_eq!(function, Function::StartsWith);
        assert_eq!(right, b"django/".as_slice().into());
        self.0.set(self.0.get() + 1);
        Err(WrongBinding)
    }
    fn evaluate_bound(
        &self,
        comparison: &BoundComparison,
        text: TextBytes<'_>,
    ) -> PredicateOutcome {
        PredicateOutcome::from((comparison, text))
    }
}

/// Bind normally but give a deliberately different answer for every subject.
struct RejectVerdict<'a, B>(&'a B);

impl<B: ExpressionBindingServicePort> ExpressionBindingServicePort for RejectVerdict<'_, B> {
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.0.bind_expression(function, right)
    }

    fn evaluate_bound(
        &self,
        _comparison: &BoundComparison,
        _text: TextBytes<'_>,
    ) -> PredicateOutcome {
        PredicateOutcome::Fails
    }
}

#[test]
fn row_and_file_dispatch_use_the_injected_binder_for_the_entire_scan() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let id = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let items = crate::scalar_selection::factory::new(Off);
    let worker =
        crate::compare::factory::new(crate::run_factory::evaluation(items.clone(), &Off), Off);
    let scalar = super::factory::new(Off, items);
    let binder = RejectPrefix(Cell::new(0));
    let columns: &[SourceColumns<TestCursor<'_>>] = &[];
    let flat = flat_eval::factory::new(Off);
    let compiler = flat_tests::open_compiler(&flat, columns);
    let mut answers = AnswerBank::default();
    let predicate = Scalar::Call(
        Function::StartsWith,
        vec![
            Scalar::Value(CellKind::File, 1_u64.into()),
            Scalar::Value(CellKind::Symbol, u64::from(u32::from(id)).into()),
        ],
    );
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    {
        let mut rejected = session(&scalar, &binder, &mut words);
        {
            let mut scan = rejected.row_machine(&mut answers)(columns);
            let predicate = compiler.compile_value(&predicate);
            assert_eq!(scan.execute_program(&predicate, &[]), Err(WrongBinding));
            assert_eq!(scan.execute_program(&predicate, &[]), Err(WrongBinding));
            assert_eq!(binder.0.get(), 2);
        }
        assert_eq!(
            rejected.run_file(&predicate, 1_u64.into()),
            Err(WrongBinding)
        );
    }
    assert_eq!(binder.0.get(), 3);
    {
        let overridden = RejectVerdict(&worker);
        let mut rejecting = session(&scalar, &overridden, &mut words);
        let no = ScalarCell(CellKind::Flag, 0_u64.into());
        assert_eq!(
            rejecting.row_machine(&mut answers)(columns)
                .execute_program(&compiler.compile_value(&predicate), &[]),
            Ok(no)
        );
        assert_eq!(rejecting.run_file(&predicate, 1_u64.into()), Ok(no));
    }
    let mut accepting = session(&scalar, &worker, &mut words);
    assert_eq!(
        accepting.row_machine(&mut answers)(columns)
            .execute_program(&compiler.compile_value(&predicate), &[]),
        Ok(yes)
    );
    assert_eq!(accepting.run_file(&predicate, 1_u64.into()), Ok(yes));
    assert_eq!(binder.0.get(), 3);
}

#[test]
fn symbol_answers_reuse_positive_and_negative_verdicts_across_pages() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut base = dictionaries.layer(&FrozenDictionary::default());
    let accepted = dictionaries.intern(&mut base, b"base0".as_slice().into());
    let rejected = dictionaries.intern(&mut base, b"base1".as_slice().into());
    let frozen = dictionaries.freeze(base);
    let mut dictionary = dictionaries.layer(&frozen);
    // Local verdicts deliberately disagree with the base at the same offset.
    let mut entries = vec![(accepted, true), (rejected, false)];
    entries.extend((1_u32..=1026).map(|i| {
        let text = format!("{i:04}");
        let id = dictionaries.intern(&mut dictionary, text.as_bytes().into());
        (id, i.is_multiple_of(2))
    }));
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let worker = crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off);
    let predicate = worker
        .bind(Function::Matches, b"[02468]$".as_slice().into())
        .expect("even digit suffix");
    let cells = CellWorker::from(&worker);
    let mut evaluator = cells.loan(&mut words);
    let mut bank = AnswerBank::default();
    bank.matchers.push(AnswerPages::default());
    for &(id, expected) in entries.iter().chain(entries.iter().rev()) {
        let cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(id)).into());
        assert_eq!(
            evaluator.test_scalar(
                &predicate,
                cell,
                AnswerScope::Worker(AnswerSlot(0)),
                &mut bank
            ),
            ScalarCell::from(expected)
        );
    }
    assert_eq!(bank.matchers[0].evaluations.0, entries.len());
    assert_eq!(bank.dirty_local.len(), 1);
    assert!(!bank.matchers[0].base.tested.is_empty());
    assert!(bank.matchers[0].local.tested.len() >= 3);
}

#[test]
fn one_column_scan_reuses_the_workers_positive_and_negative_symbol_answers() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let mut input = [[0_u64; 10]; 2];
    for (row, text) in input.iter_mut().zip(["src/ok", "other"]) {
        let id = dictionaries.intern(&mut dictionary, text.as_bytes().into());
        row[5] = u64::from(u32::from(id));
    }
    let table = TestTable::from_rows(&crate::test_operations::schema(), &[&input[0], &input[1]]);
    let reader = table.reader();
    let columns = [SourceColumns(vec![reader.column(5.into())])];
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let observer = ScanRecorder {
        scope: "row scan",
        events: Recorder::default(),
    };
    let scalar = super::factory::new(observer.clone(), crate::scalar_selection::factory::new(Off));
    let binding = crate::compare::concepts::evaluation_binding::factory::new(
        scalar,
        crate::run_factory::globs(&Off),
        Off,
    );
    let worker = crate::compare::factory::new(binding, Off);
    let predicate = Scalar::Test(
        worker
            .bind(Function::StartsWith, b"src/".as_slice().into())
            .unwrap(),
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        AnswerScope::Worker(AnswerSlot(0)),
    );
    let mut evaluator = worker.evaluation()(&mut words);
    let mut bank = AnswerBank::default();
    bank.matchers.push(AnswerPages::default());
    {
        let flat = flat_eval::factory::new(Off);
        let compiler = flat_tests::open_compiler(&flat, &columns);
        let mut scan = evaluator.row_machine(&mut bank)(&columns);
        let predicate = compiler.compile_value(&predicate);
        for (row, expected) in [(0, true), (1, false), (1, false), (0, true)] {
            assert_eq!(
                scan.execute_program(&predicate, &[row.into()]),
                Ok(ScalarCell::from(expected))
            );
        }
    }
    assert_eq!(
        observer.events,
        Calls(
            "ryo_operators::compare::concepts::scalar_vm::service::row_machine",
            1
        )
    );
    assert_eq!(bank.matchers[0].evaluations.0, 2);
    assert_eq!(bank.dirty_local.len(), 1);
}

#[test]
fn nested_calls_preserve_live_arguments_and_ordered_membership_in_both_scopes() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let [prefix, mixed, expected] = ["path/", "FiLe", "path/file7"].map(|text| {
        u64::from(u32::from(
            dictionaries.intern(&mut dictionary, text.as_bytes().into()),
        ))
    });
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let worker = crate::run_factory::native_evaluation(&Off);
    let mut vm = worker.evaluation()(&mut words);
    let symbol = |word: u64| Scalar::Value(CellKind::Symbol, word.into());
    let concat = || {
        Scalar::Call(
            Function::Concat,
            vec![
                symbol(prefix),
                Scalar::Call(Function::Lower, vec![symbol(mixed)]),
                Scalar::Value(CellKind::Number, 7.into()),
            ],
        )
    };
    let reject = || {
        Scalar::RejectedPattern(
            "[".to_owned().into(),
            Arc::new("invalid".to_owned().into()),
            vec![],
        )
    };
    let member = |items| Scalar::Member(Box::new(concat()), items, Membership::Inside);
    let accepted = member(vec![symbol(prefix), symbol(expected), reject()]);
    let failed = member(vec![symbol(prefix), reject(), symbol(expected)]);
    let columns: &[SourceColumns<TestCursor<'_>>] = &[];
    let flat = flat_eval::factory::new(Off);
    let compiler = flat_tests::open_compiler(&flat, columns);
    let mut bank = AnswerBank::default();
    let yes = ScalarCell::from(true);
    let text = ScalarCell(CellKind::Symbol, expected.into());
    for (term, value) in [(&accepted, yes), (&concat(), text)] {
        assert_eq!(vm.run_file(term, 1.into()), Ok(value));
        let program = compiler.compile_value(term);
        assert_eq!(
            vm.row_machine(&mut bank)(columns).execute_program(&program, &[]),
            Ok(value)
        );
    }
    let failure = vm.run_file(&failed, 1.into());
    assert!(matches!(failure, Err(OperatorFault::InvalidPattern(_))));
    let program = compiler.compile_value(&failed);
    assert_eq!(
        vm.row_machine(&mut bank)(columns).execute_program(&program, &[]),
        failure
    );
}

#[test]
fn branches_guard_dynamic_pattern_faults_and_recover_on_the_next_row() {
    check_dynamic_pattern(
        &crate::run_factory::native_evaluation(&Off),
        Function::Matches,
    );
}

#[test]
fn file_rejection_cannot_mask_a_remapped_row_pattern_fault() {
    let remap = Remap(Function::StartsWith, Function::Matches);
    check_dynamic_pattern(
        &crate::run_factory::evaluation(remap, &Off),
        Function::StartsWith,
    );
}

fn check_dynamic_pattern(worker: &impl EvaluationBindingServicePort, function: Function) {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let [subject, bad, good] = ["abc", "[", "^a"].map(|text| {
        u64::from(u32::from(
            dictionaries.intern(&mut dictionary, text.as_bytes().into()),
        ))
    });
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let mut vm = worker.evaluation()(&mut words);
    let input = TestTable::from_rows(
        &crate::test_dispatch::numeric_shape(2),
        &[&[1, bad], &[0, bad], &[0, good]],
    );
    let reader = input.reader();
    let columns = [SourceColumns(vec![
        reader.column(0.into()),
        reader.column(1.into()),
    ])];
    let pattern = || {
        Scalar::Call(
            function,
            vec![
                Scalar::Value(CellKind::Symbol, subject.into()),
                Scalar::Column(0.into(), 1.into(), CellKind::Symbol),
            ],
        )
    };
    let condition = Scalar::Or(
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Flag)),
        Box::new(pattern()),
    );
    let file_false = Scalar::Not(Box::new(Scalar::Value(CellKind::Flag, 1.into())));
    let filter = Scalar::And(Box::new(pattern()), Box::new(file_false));
    assert_eq!(
        vm.file_rejection(&filter, 1.into(), FileDomain::General),
        FileDecision::Proceed
    );
    let flat = flat_eval::factory::new(Off);
    let compiler = flat_tests::open_compiler(&flat, &columns);
    let code = compiler.compile_value(&condition);
    let mut answers = AnswerBank::default();
    {
        let mut scan = vm.row_machine(&mut answers)(&columns);
        assert_eq!(
            scan.execute_program(&code, &[0.into()])
                .map(PredicateOutcome::from),
            Ok(PredicateOutcome::Holds)
        );
        assert!(matches!(
            scan.execute_program(&code, &[1.into()])
                .map(PredicateOutcome::from),
            Err(OperatorFault::InvalidPattern(_))
        ));
        for row in [2, 0, 2] {
            assert_eq!(
                scan.execute_program(&code, &[row.into()])
                    .map(PredicateOutcome::from),
                Ok(PredicateOutcome::Holds)
            );
        }
    }
    assert_eq!(answers.dynamic_compilations.0, 1);
}

#[test]
fn file_rejection_preserves_the_first_reached_pattern_fault() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut words = Context {
        dictionary: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let worker = crate::run_factory::native_evaluation(&Off);
    let mut vm = worker.evaluation()(&mut words);
    let file = 1_u64.into();
    let domain = FileDomain::SingleFileClean;
    let reject = || {
        let path = || Box::new(Scalar::Column(0.into(), 0.into(), CellKind::File));
        Scalar::Compare(Comparator::NotEqual, path(), path())
    };
    let fault = |pattern: &str, reason: &str| {
        Scalar::RejectedPattern(
            pattern.to_owned().into(),
            Arc::new(reason.to_owned().into()),
            vec![],
        )
    };
    let first = ("[", "unclosed class");
    let second = ("(", "unclosed group");
    let and = |left, right| Scalar::And(Box::new(left), Box::new(right));
    for ((pattern, reason), (later, detail)) in [(first, second), (second, first)] {
        let condition = and(fault(pattern, reason), and(fault(later, detail), reject()));
        // A file shortcut must leave the fault for the first row that reaches it.
        assert_eq!(
            vm.file_rejection(&condition, file, domain),
            FileDecision::Proceed
        );
        let expected = Err(OperatorFault::InvalidPattern(Box::new(
            InvalidPatternFault {
                pattern: pattern.to_owned().into(),
                reason: reason.to_owned().into(),
            },
        )));
        assert_eq!(vm.run_file(&condition, file), expected);
        let columns: &[SourceColumns<TestCursor<'_>>] = &[];
        let flat = flat_eval::factory::new(Off);
        let compiler = flat_tests::open_compiler(&flat, columns);
        let code = compiler.compile_value(&condition);
        assert_eq!(
            vm.row_machine(&mut AnswerBank::default())(columns).execute_program(&code, &[]),
            expected
        );
    }
    let guarded = and(reject(), fault(first.0, first.1));
    let Scalar::And(left, _) = &guarded else {
        panic!("expected a conjunction")
    };
    assert_eq!(
        vm.file_rejection(&guarded, file, domain),
        FileDecision::Rejected(left)
    );
    assert_eq!(vm.run_file(&guarded, file), Ok(ScalarCell::from(false)));
}
