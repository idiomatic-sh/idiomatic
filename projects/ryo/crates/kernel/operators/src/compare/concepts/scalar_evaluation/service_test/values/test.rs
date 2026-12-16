//! Check value resolution, comparison and cache transitions on a worker dictionary.
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::interface::CompareServicePort as _;
use crate::compare::schema::{
    DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, ScalarCell, WordSpelling,
};
use crate::compare::types::{
    AnswerBank, AnswerScope, BoundComparison, Comparator, DynamicPatternKey, Function, LiteralWord,
    Membership, Scalar, SymbolSet,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_worker::Context;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::CellKind;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[test]
fn scalar_operations_use_the_active_dictionary_and_cache() {
    let dictionaries = ryo_symbols::factory::new(Off);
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
    let binder = crate::compare::factory::new(crate::builder::native_evaluation(&Off), Off);
    let compiled = binder
        .bind(Function::StartsWith, b"django/".as_slice().into())
        .expect("valid prefix");
    check(
        &mut super::super::super::factory::new(
            &Off,
            binder.selected_functions(),
            &binder,
            &mut words,
        ),
        &compiled,
        symbol,
        path_id,
        ScalarCell(CellKind::Symbol, u64::from(u32::from(upper)).into()),
    );
}

fn check(
    service: &mut (impl ScalarEvaluationServicePort + ScalarValuesServicePort),
    predicate: &BoundComparison,
    symbol: TextId,
    path_id: TextId,
    uppercase: ScalarCell,
) {
    let file = ScalarCell(CellKind::File, 1_u64.into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let high = ScalarCell(CellKind::Number, 7_u64.into());
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    let set = [1_u64].into_iter().map(LiteralWord).collect::<SymbolSet>();
    let mut bank = AnswerBank::default();
    let shared = AnswerScope::Shared;
    let inside = Membership::Inside;
    let less = Comparator::Less;
    let pattern = ScalarCell(CellKind::Symbol, u64::from(u32::from(symbol)).into());
    check_lowercase(service, uppercase, pattern, file);
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    let no = ScalarCell(CellKind::Flag, 0_u64.into());
    assert_eq!(
        service.spelling(file),
        WordSpelling(Cow::Borrowed(b"django/input.py"))
    );
    let prefix = b"django/".as_slice().into();
    let other = b"django/input.py".as_slice().into();
    assert_eq!(
        service.spelling(pattern),
        WordSpelling(Cow::Borrowed(b"django/"))
    );
    assert_eq!(service.symbol(symbol), prefix);
    assert_eq!(service.symbol(path_id), other);
    assert_eq!(service.order_cells(high, low), Some(Ordering::Greater));
    assert_eq!(
        service.make_text(Function::Lower, &[uppercase]),
        Ok(pattern)
    );
    assert_eq!(
        service.make_text(Function::StartsWith, &[pattern]),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(service.test_scalar(predicate, file, shared, None), yes);
    assert_eq!(service.test_scalar(predicate, low, shared, None), no);
    assert_eq!(service.order_cells(low, high), Some(Ordering::Less));
    assert_eq!(service.compare_cells(less, &one, &seven, low, high), yes);
    assert_eq!(service.compare_cells(less, &seven, &one, high, low), no);
    check_null_comparisons(service);
    assert_eq!(service.evaluate_member_set(low, low.0, &set, inside), yes);
    assert_eq!(service.evaluate_member_set(high, low.0, &set, inside), no);
    let key = DynamicPatternKey {
        function: Function::GlobAny,
        symbol,
    };
    let scope = DynamicPatternScope::Local;
    let glob = Function::GlobAny;
    let mut matching = AnswerBank::default();
    assert_eq!(
        service.evaluate_dynamic_pattern(glob, pattern, pattern, &mut matching),
        Ok(yes)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut matching, key, scope, pattern),
        Some(yes)
    );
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
