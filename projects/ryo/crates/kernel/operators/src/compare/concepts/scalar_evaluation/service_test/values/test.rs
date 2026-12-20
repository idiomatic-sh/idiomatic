//! Check value resolution, comparison and cache transitions on a worker dictionary.
use super::super::super::service::ScalarEvaluationService;
use super::super::Selected;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::compare::interface::CompareServicePort as _;
use crate::compare::schema::{
    AnswerCache, CachedPatternEvaluation, CellOrder, DynamicPatternScope, DynamicPatternSlot,
    DynamicPatternState, PatternSlotLookup, ScalarCell, WordSpelling,
};
use crate::compare::types::{
    AnswerBank, AnswerScope, BoundComparison, Comparator, DynamicPatternKey, Function, LiteralWord,
    Membership, Scalar, SymbolSet,
};
use crate::operator_catalog::errors::OperatorFault::{WrongBinding, WrongTest};
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_worker::Context;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::types::CellKind;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[test]
fn scalar_operations_use_the_active_dictionary_and_cache() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let symbol = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let path_id = dictionaries.intern(&mut dictionary, b"django/input.py".as_slice().into());
    let upper = dictionaries.intern(&mut dictionary, b"DJANGO/".as_slice().into());
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let binder = crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off);
    let compiled = binder
        .bind(Function::StartsWith, b"django/".as_slice().into())
        .expect("valid prefix");
    // The native worker also provides private cell operations. Other workers
    // only promise the public evaluator contract.
    let worker = ScalarEvaluationService::new(Off, Selected(binder.selected_functions()));
    check(
        &worker,
        &binder,
        &mut words,
        &compiled,
        symbol,
        path_id,
        ScalarCell(CellKind::Symbol, u64::from(u32::from(upper)).into()),
    );
}

fn check<'a, S, B, W>(
    worker: &'a S,
    binder: &'a B,
    words: &'a mut W,
    predicate: &BoundComparison,
    symbol: TextId,
    path_id: TextId,
    uppercase: ScalarCell,
) where
    S: ScalarWorkerServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
    S::Session<'a, B, W>: ScalarValuesServicePort,
{
    let mut service = S::Session::from((worker.scalar_policy(), words, binder));
    let file = ScalarCell(CellKind::File, 1_u64.into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let high = ScalarCell(CellKind::Number, 7_u64.into());
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    let set = [1_u64].into_iter().map(LiteralWord).collect::<SymbolSet>();
    let shared = AnswerScope::Shared;
    let inside = Membership::Inside;
    let less = Comparator::Less;
    let greater = Ordering::Greater;
    let lesser = Ordering::Less;
    let pattern = ScalarCell(CellKind::Symbol, u64::from(u32::from(symbol)).into());
    check_lowercase(&mut service, uppercase, pattern, file);
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    let no = ScalarCell(CellKind::Flag, 0_u64.into());
    let prefix = TextBytes::from(b"django/".as_slice());
    let other = TextBytes::from(b"django/input.py".as_slice());
    let directory = WordSpelling(Cow::Borrowed(b"django/"));
    let path = WordSpelling(Cow::Borrowed(b"django/input.py"));
    assert_eq!(service.spelling(file), path);
    assert_eq!(service.spelling(pattern), directory);
    assert_eq!(service.symbol(symbol), prefix);
    assert_eq!(service.symbol(path_id), other);
    let lower = Function::Lower;
    let starts = Function::StartsWith;
    let input = [uppercase];
    let text = [pattern];
    assert_eq!(service.make_text(lower, &input), Ok(pattern));
    assert_eq!(service.make_text(starts, &text), Err(WrongBinding));
    assert_eq!(service.make_text(lower, &input), Ok(pattern));
    assert_eq!(
        service.test_scalar(predicate, file, shared, AnswerCache::Disabled),
        yes
    );
    assert_eq!(
        service.test_scalar(predicate, low, shared, AnswerCache::Disabled),
        no
    );
    assert_eq!(service.order_cells(high, low), CellOrder::Ordered(greater));
    assert_eq!(service.order_cells(low, high), CellOrder::Ordered(lesser));
    assert_eq!(service.compare_cells(less, &one, &seven, low, high), yes);
    assert_eq!(service.compare_cells(less, &seven, &one, high, low), no);
    check_null_comparisons(&mut service);
    let kind = CellKind::Number;
    assert_eq!(service.evaluate_member_set(low, kind, &set, inside), yes);
    assert_eq!(service.evaluate_member_set(high, kind, &set, inside), no);
    let mut bank = AnswerBank::default();
    let key = DynamicPatternKey {
        function: Function::GlobAny,
        symbol,
    };
    let scope = DynamicPatternScope::Local;
    let glob = Function::GlobAny;
    let mut matching = AnswerBank::default();
    let invalid = Function::Lower;
    assert_eq!(
        service.evaluate_dynamic_pattern(glob, pattern, pattern, &mut matching),
        Ok(yes)
    );
    assert_eq!(
        service.evaluate_dynamic_pattern(invalid, pattern, pattern, &mut matching),
        Err(WrongTest)
    );
    assert_eq!(
        service.evaluate_dynamic_pattern(glob, pattern, pattern, &mut matching),
        Ok(yes)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut matching, key, scope, pattern),
        CachedPatternEvaluation::Evaluated(yes)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut matching, key, scope, file),
        CachedPatternEvaluation::Evaluated(no)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut matching, key, scope, pattern),
        CachedPatternEvaluation::Evaluated(yes)
    );
    let missing = DynamicPatternSlot {
        key,
        scope,
        state: DynamicPatternState::Missing,
    };
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, low, &mut bank),
        PatternSlotLookup::Uncacheable
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, pattern, &mut bank),
        PatternSlotLookup::Resolved(missing)
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, low, &mut bank),
        PatternSlotLookup::Uncacheable
    );
    check_cache_population(&mut service, &mut bank, key, pattern, file);
}

fn check_cache_population(
    service: &mut impl ScalarValuesServicePort,
    bank: &mut AnswerBank,
    key: DynamicPatternKey,
    pattern: ScalarCell,
    file: ScalarCell,
) {
    let scope = DynamicPatternScope::Local;
    let glob = Function::GlobAny;
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    let no = ScalarCell(CellKind::Flag, 0_u64.into());
    assert_eq!(
        service.evaluate_dynamic_pattern(Function::Lower, file, low, bank),
        Err(WrongTest)
    );
    let cached = DynamicPatternSlot {
        key,
        scope,
        state: DynamicPatternState::Cached,
    };
    assert_eq!(
        service.eval_cached_dynamic_pattern(bank, key, scope, file),
        CachedPatternEvaluation::Miss
    );
    assert_eq!(
        service.evaluate_dynamic_pattern(glob, file, pattern, bank),
        Ok(no)
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(glob, pattern, bank),
        PatternSlotLookup::Resolved(cached)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(bank, key, scope, file),
        CachedPatternEvaluation::Evaluated(no)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(bank, key, scope, pattern),
        CachedPatternEvaluation::Evaluated(yes)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(bank, key, scope, file),
        CachedPatternEvaluation::Evaluated(no)
    );
}

/// The expression must resolve to the existing lowercase prefix in this worker's dictionary.
fn check_lowercase(
    service: &mut impl ScalarEvaluationServicePort,
    uppercase: ScalarCell,
    expected: ScalarCell,
    file: ScalarCell,
) {
    let lower = Scalar::Call(
        Function::Lower,
        vec![Scalar::Value(uppercase.0, uppercase.1)],
    );
    assert_eq!(service.evaluate_file(&lower, file.1), Ok(expected));
}

fn check_null_comparisons(service: &mut impl ScalarValuesServicePort) {
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    let no = ScalarCell(CellKind::Flag, 0_u64.into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let column = Scalar::Column(0.into(), 0.into(), CellKind::Number);
    let absent = ScalarCell(CellKind::Number, u64::MAX.into());
    let null = Scalar::Value(absent.0, absent.1);
    assert_eq!(
        service.compare_cells(Comparator::Equal, &column, &column, absent, absent),
        no
    );
    assert_eq!(
        service.compare_cells(Comparator::NotEqual, &column, &column, absent, absent),
        yes
    );
    assert_eq!(
        service.compare_cells(Comparator::NotEqual, &column, &null, low, absent),
        no
    );
}
