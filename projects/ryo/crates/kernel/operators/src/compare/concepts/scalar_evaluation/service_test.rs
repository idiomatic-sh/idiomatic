//! Check the scanner's active dictionary and independently known outcomes.
use super::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort as _;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::schema::FileDecision;
use crate::compare::schema::{
    DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, ScalarCell, WordSpelling,
};
use crate::compare::types::{
    AnswerBank, AnswerPages, AnswerScope, AnswerSlot, BoundComparison, Comparator,
    DynamicPatternKey, LiteralWord, Membership, Scalar, SymbolSet,
};
use crate::match_binding::interface::MatchBindingServicePort as _;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault::WrongBinding;
use crate::scalar_match::interface::ScalarMatchServicePort as _;
use crate::test_tables::TestCursor;
use crate::test_worker::Context;
use crate::{
    compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::FunctionItems, compare::types::PredicateOutcome,
    operator_catalog::errors::OperatorFault,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::types::CellKind;
use std::borrow::Cow;
use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[test]
fn evaluation_uses_the_borrowed_worker_dictionary_and_file_path() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let symbol = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let compiled =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off)
            .bind(Function::StartsWith, b"django/".as_slice().into())
            .expect("valid prefix");
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let file = CellKind::File;
    assert_eq!(
        service
            .matcher(&mut words)
            .matched(file, 1_u64.into(), &compiled),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service
            .matcher(&mut words)
            .matched(CellKind::Number, 1_u64.into(), &compiled),
        PredicateOutcome::Fails
    );
    let scalar = ScalarCell(CellKind::Symbol, u64::from(u32::from(symbol)).into());
    {
        let items = FunctionItems;
        let mut evaluator = super::factory::values(&Off, &items, &service, &mut words);
        let low = ScalarCell(CellKind::Number, 1_u64.into());
        let high = ScalarCell(CellKind::Number, 7_u64.into());
        assert_eq!(evaluator.order_cells(high, low), Some(Ordering::Greater));
        assert_eq!(
            evaluator.spelling(scalar),
            WordSpelling(Cow::Borrowed(b"django/"))
        );
        let mut bank = AnswerBank::default();
        let scope = DynamicPatternScope::Local;
        let key = DynamicPatternKey {
            function: Function::GlobAny,
            symbol,
        };
        assert_eq!(
            evaluator.evaluate_dynamic_pattern(Function::GlobAny, scalar, scalar, &mut bank),
            Ok(ScalarCell(CellKind::Flag, 1_u64.into()))
        );
        assert_eq!(
            evaluator.eval_cached_dynamic_pattern(&mut bank, key, scope, scalar),
            Some(ScalarCell(CellKind::Flag, 1_u64.into()))
        );
    }
    let set = [1_u64].into_iter().map(LiteralWord).collect::<SymbolSet>();
    let kit = Recorder::default();
    check(
        &mut super::factory::new(&kit, &FunctionItems, &service, &mut words),
        &kit,
        &compiled,
    );
    check_values(
        &mut super::factory::values(&Off, &FunctionItems, &service, &mut words),
        &compiled,
        symbol,
        &set,
    );
}

fn check_file_rejection(
    service: &mut impl ScalarEvaluationServicePort,
    file: ScalarCell,
    low: ScalarCell,
    high: ScalarCell,
) {
    let value = |cell: ScalarCell| Box::new(Scalar::Value(cell.0, cell.1));
    let passing = Scalar::Compare(Comparator::Less, value(low), value(high));
    let denied = Scalar::Compare(Comparator::Less, value(high), value(low));
    let domain = FileDomain::General;
    assert!(matches!(
        service.file_rejection(&passing, file.1, domain),
        FileDecision::Proceed
    ));
    let right = Box::new(denied);
    let expected = std::ptr::from_ref(right.as_ref());
    let filter = Scalar::And(Box::new(passing), right);
    let FileDecision::Rejected(failed) = service.file_rejection(&filter, file.1, domain) else {
        panic!("second conjunct rejects the file")
    };
    assert!(std::ptr::eq(failed, expected));

    let reject = || Box::new(Scalar::Compare(Comparator::Less, value(high), value(low)));
    let left = reject();
    let expected_left = std::ptr::from_ref(left.as_ref());
    let both = Scalar::And(left, reject());
    let FileDecision::Rejected(first) = service.file_rejection(&both, file.1, domain) else {
        panic!("both conjuncts reject the file")
    };
    assert!(std::ptr::eq(first, expected_left));
}

fn check(
    service: &mut (
             impl ScalarEvaluationServicePort
             + ScalarBindingsServicePort<Selection = FunctionItems>
             + ObservationServicePort<Kit = Recorder>
         ),
    kit: &Recorder,
    predicate: &BoundComparison,
) {
    assert_eq!(
        service.selected_functions().select(Function::StartsWith),
        Function::StartsWith
    );
    assert!(std::ptr::eq(service.operation_observer(), kit));
    let file = ScalarCell(CellKind::File, 1_u64.into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let high = ScalarCell(CellKind::Number, 7_u64.into());
    assert_eq!(
        service.matched(file.0, file.1, predicate),
        PredicateOutcome::Holds
    );
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    let bad = Scalar::Call(Function::StartsWith, vec![]);
    assert_eq!(service.evaluate_file(&one, file.1), Ok(low));
    assert_eq!(service.evaluate_file(&bad, file.1), Err(WrongBinding));
    check_file_rejection(service, file, low, high);
    let mut bank = AnswerBank::default();
    let columns: &[Vec<TestCursor<'_>>] = &[];
    assert_eq!(
        service.evaluate_row(&seven, columns, &[], &mut bank),
        Ok(high)
    );
    assert_eq!(
        service.evaluate_row(&bad, columns, &[], &mut bank),
        Err(WrongBinding)
    );
}
fn check_values(
    service: &mut impl ScalarValuesServicePort,
    predicate: &BoundComparison,
    symbol: TextId,
    set: &SymbolSet,
) {
    let shared = AnswerScope::Shared;
    let inside = Membership::Inside;
    let less = Comparator::Less;
    let file = ScalarCell(CellKind::File, 1_u64.into());
    let pattern = ScalarCell(CellKind::Symbol, u64::from(u32::from(symbol)).into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let high = ScalarCell(CellKind::Number, 7_u64.into());
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    let no = ScalarCell(CellKind::Flag, 0_u64.into());
    assert_eq!(
        service.spelling(file),
        WordSpelling(Cow::Borrowed(b"django/input.py"))
    );
    assert_eq!(service.symbol(symbol), b"django/".as_slice().into());
    assert_eq!(service.make_text(Function::Lower, &[pattern]), Ok(pattern));
    assert_eq!(
        service.make_text(Function::StartsWith, &[pattern]),
        Err(WrongBinding)
    );
    assert_eq!(service.test_scalar(predicate, file, shared, None), yes);
    assert_eq!(service.test_scalar(predicate, low, shared, None), no);
    assert_eq!(service.order_cells(low, high), Some(Ordering::Less));
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    assert_eq!(service.compare_cells(less, &one, &seven, low, high), yes);
    assert_eq!(service.compare_cells(less, &seven, &one, high, low), no);
    assert_eq!(service.evaluate_member_set(low, low.0, set, inside), yes);
    assert_eq!(service.evaluate_member_set(high, low.0, set, inside), no);
    let mut bank = AnswerBank::default();
    let key = DynamicPatternKey {
        function: Function::GlobAny,
        symbol,
    };
    let scope = DynamicPatternScope::Local;
    let glob = Function::GlobAny;
    assert_eq!(
        service.evaluate_dynamic_pattern(Function::Lower, file, low, &mut bank),
        Err(OperatorFault::WrongTest)
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, low, &mut bank),
        None
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, pattern, &mut bank),
        Some(DynamicPatternSlot {
            key,
            scope,
            state: DynamicPatternState::Missing
        })
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut bank, key, scope, file),
        None
    );
    assert_eq!(
        service.evaluate_dynamic_pattern(glob, file, pattern, &mut bank),
        Ok(no)
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, pattern, &mut bank),
        Some(DynamicPatternSlot {
            key,
            scope,
            state: DynamicPatternState::Cached
        })
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut bank, key, scope, file),
        Some(no)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut bank, key, scope, pattern),
        Some(yes)
    );
}

#[derive(Clone)]
struct Suffix;
impl ScalarSelectionServicePort for Suffix {
    fn select(&self, function: Function) -> Function {
        if function == Function::StartsWith {
            Function::EndsWith
        } else {
            function
        }
    }
}

#[test]
fn file_gate_borrows_selection_and_recorder_from_the_active_worker() {
    let dictionaries = ryo_symbols::factory::new(Off);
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
    let worker =
        crate::compare::factory::new(crate::builder::evaluation(Suffix, &kit), kit.clone());
    let ordinary =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let domain = FileDomain::SingleFileClean;
    assert!(matches!(
        ordinary
            .evaluation(&mut words)
            .file_rejection(&predicate, 1_u64.into(), domain),
        FileDecision::Proceed
    ));
    let FileDecision::Rejected(failed) =
        worker
            .evaluation(&mut words)
            .file_rejection(&predicate, 1_u64.into(), domain)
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
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let id = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let items = FunctionItems;
    let worker = crate::compare::factory::new(crate::builder::evaluation(items, &Off), Off);
    let binder = RejectPrefix(Cell::new(0));
    let columns: &[Vec<TestCursor<'_>>] = &[];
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
        let mut rejected = super::factory::new(&Off, &items, &binder, &mut words);
        assert_eq!(
            rejected.evaluate_row(&predicate, columns, &[], &mut answers),
            Err(WrongBinding)
        );
        assert_eq!(
            rejected.evaluate_file(&predicate, 1_u64.into()),
            Err(WrongBinding)
        );
    }
    assert_eq!(binder.0.get(), 2);
    {
        let overridden = RejectVerdict(&worker);
        let mut rejecting = super::factory::new(&Off, &items, &overridden, &mut words);
        let no = ScalarCell(CellKind::Flag, 0_u64.into());
        assert_eq!(
            rejecting.evaluate_row(&predicate, columns, &[], &mut answers),
            Ok(no)
        );
        assert_eq!(rejecting.evaluate_file(&predicate, 1_u64.into()), Ok(no));
    }
    let mut accepting = super::factory::new(&Off, &items, &worker, &mut words);
    assert_eq!(
        accepting.evaluate_row(&predicate, columns, &[], &mut answers),
        Ok(yes)
    );
    assert_eq!(accepting.evaluate_file(&predicate, 1_u64.into()), Ok(yes));
    assert_eq!(binder.0.get(), 2);
}

#[test]
fn symbol_answers_reuse_positive_and_negative_verdicts_across_pages() {
    let dictionaries = ryo_symbols::factory::new(Off);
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
    let worker = crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let predicate = worker
        .bind(Function::Matches, b"[02468]$".as_slice().into())
        .expect("even digit suffix");
    let mut evaluator = super::factory::values(&Off, &FunctionItems, &worker, &mut words);
    let mut bank = AnswerBank::default();
    bank.matchers.push(AnswerPages::default());
    for &(id, expected) in entries.iter().chain(entries.iter().rev()) {
        let cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(id)).into());
        assert_eq!(
            evaluator.test_scalar(
                &predicate,
                cell,
                AnswerScope::Worker(AnswerSlot(0)),
                Some(&mut bank)
            ),
            ScalarCell::from(expected)
        );
    }
    assert_eq!(bank.matchers[0].evaluations.0, entries.len());
    assert_eq!(bank.dirty_local.len(), 1);
    assert!(!bank.matchers[0].base.tested.is_empty());
    assert!(bank.matchers[0].local.tested.len() >= 3);
}
