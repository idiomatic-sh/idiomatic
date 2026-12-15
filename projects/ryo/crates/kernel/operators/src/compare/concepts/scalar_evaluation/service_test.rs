//! Check the scanner's active dictionary and independently known outcomes.
use super::interface::ScalarEvaluationServicePort;
use crate::compare::schema::{
    DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, ScalarCell, WordSpelling,
};
use crate::compare::types::{
    AnswerBank, AnswerScope, Comparator, DynamicPatternKey, Membership, Scalar,
};
use crate::operator_catalog::errors::OperatorFault::WrongBinding;
use crate::{CompareService, CompareServicePort as _, Function, PredicateOutcome};
use crate::{
    match_binding::interface::MatchBindingServicePort as _,
    scalar_match::interface::ScalarMatchServicePort as _,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::types::CellKind;
use std::borrow::Cow;
use std::cmp::Ordering;
#[test]
fn evaluation_uses_the_borrowed_worker_dictionary_and_file_path() {
    use ryo_symbols::lookup::types::FrozenDictionary;
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let symbol = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = crate::test_worker::Context {
        dictionaries,
        dictionary,
        rendered: std::collections::BTreeMap::new(),
        bytes: vec![],
    };
    let compiled = CompareService::new(crate::FunctionItems::all(), Off)
        .bind(Function::StartsWith, b"django/".as_slice().into())
        .expect("valid prefix");
    let service = CompareService::new(crate::FunctionItems::all(), Off);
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
        let items = crate::FunctionItems::all();
        let mut evaluator = super::factory::new(&Off, &items, &service, &mut words);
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
        let glob = service
            .bind(Function::GlobAny, b"django/".as_slice().into())
            .expect("valid literal glob");
        crate::compare::service::store_dynamic_pattern(&mut bank, key, scope, glob);
        assert_eq!(
            evaluator.eval_cached_dynamic_pattern(&mut bank, key, scope, scalar),
            Some(ScalarCell(CellKind::Flag, 1_u64.into()))
        );
    }
    let set = [1_u64]
        .into_iter()
        .map(crate::compare::types::LiteralWord)
        .collect::<crate::compare::types::SymbolSet>();
    check(
        &mut super::factory::new(&Off, &crate::FunctionItems::all(), &service, &mut words),
        &compiled,
        symbol,
        &set,
    );
}

fn check(
    service: &mut impl ScalarEvaluationServicePort,
    predicate: &crate::compare::types::BoundComparison,
    symbol: ryo_symbols::lookup::types::TextId,
    set: &crate::compare::types::SymbolSet,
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
    assert_eq!(
        service.matched(file.0, file.1, predicate),
        PredicateOutcome::Holds
    );
    assert_eq!(service.test_scalar(predicate, file, shared, None), yes);
    assert_eq!(service.test_scalar(predicate, low, shared, None), no);
    assert_eq!(service.order_cells(low, high), Some(Ordering::Less));
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    let bad = Scalar::Call(Function::StartsWith, vec![]);
    assert_eq!(service.evaluate_file(&one, file.1), Ok(low));
    assert_eq!(service.evaluate_file(&bad, file.1), Err(WrongBinding));
    assert_eq!(service.compare_cells(less, &one, &seven, low, high), yes);
    assert_eq!(service.compare_cells(less, &seven, &one, high, low), no);
    assert_eq!(service.evaluate_member_set(low, low.0, set, inside), yes);
    assert_eq!(service.evaluate_member_set(high, low.0, set, inside), no);
    let mut bank = AnswerBank::default();
    let columns: &[Vec<crate::test_tables::TestCursor<'_>>] = &[];
    assert_eq!(
        service.evaluate_row(&seven, columns, &[], &mut bank),
        Ok(high)
    );
    assert_eq!(
        service.evaluate_row(&bad, columns, &[], &mut bank),
        Err(WrongBinding)
    );
    let key = DynamicPatternKey {
        function: Function::GlobAny,
        symbol,
    };
    let scope = DynamicPatternScope::Local;
    let glob = Function::GlobAny;
    assert_eq!(
        service.evaluate_dynamic_pattern(Function::Lower, file, low, &mut bank),
        Err(crate::operator_catalog::errors::OperatorFault::WrongTest)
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

struct Suffix;
impl crate::ScalarSelectionServicePort for Suffix {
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
    use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort as _;
    use crate::operands::types::FileDomain;
    use ryo_symbols::lookup::types::FrozenDictionary;
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let symbol = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = crate::test_worker::Context {
        dictionaries,
        dictionary,
        rendered: std::collections::BTreeMap::new(),
        bytes: vec![],
    };
    let predicate = Scalar::Call(
        Function::StartsWith,
        vec![
            Scalar::Column(0.into(), 0.into(), CellKind::File),
            Scalar::Value(CellKind::Symbol, u64::from(u32::from(symbol)).into()),
        ],
    );
    let kit = instrumentation::recording::Recorder::default();
    let worker = CompareService::new(Suffix, kit.clone());
    let ordinary = CompareService::new(crate::FunctionItems::all(), Off);
    let domain = FileDomain::SingleFileClean;
    assert!(
        ordinary
            .evaluation(&mut words)
            .file_rejection(&predicate, 1_u64.into(), domain)
            .is_none()
    );
    let failed = worker
        .evaluation(&mut words)
        .file_rejection(&predicate, 1_u64.into(), domain)
        .unwrap();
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
struct RejectPrefix(std::cell::Cell<usize>);

impl crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort
    for RejectPrefix
{
    fn bind_expression(
        &self,
        function: Function,
        right: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> Result<crate::BoundComparison, crate::OperatorFault> {
        assert_eq!(function, Function::StartsWith);
        assert_eq!(right, b"django/".as_slice().into());
        self.0.set(self.0.get() + 1);
        Err(WrongBinding)
    }
}

#[test]
fn row_and_file_dispatch_use_the_injected_binder_for_the_entire_scan() {
    use ryo_symbols::lookup::types::FrozenDictionary;
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let id = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let mut words = crate::test_worker::Context {
        dictionaries,
        dictionary,
        rendered: std::collections::BTreeMap::new(),
        bytes: vec![],
    };
    let items = crate::FunctionItems::all();
    let worker = CompareService::new(items.clone(), Off);
    let binder = RejectPrefix(std::cell::Cell::new(0));
    let columns: &[Vec<crate::test_tables::TestCursor<'_>>] = &[];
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
    let mut accepting = super::factory::new(&Off, &items, &worker, &mut words);
    assert_eq!(
        accepting.evaluate_row(&predicate, columns, &[], &mut answers),
        Ok(yes)
    );
    assert_eq!(accepting.evaluate_file(&predicate, 1_u64.into()), Ok(yes));
    assert_eq!(binder.0.get(), 2);
}
