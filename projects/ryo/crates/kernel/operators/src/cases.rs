//! Check a historical operator observation before emitting its ledger receipt.
use crate::operator_catalog::collections::operators::interface::OperatorRecipeServicePort as _;
use ryo_symbols::intern::interface::InternServicePort as _;
use std::fmt::Debug;

/// A value or refusal emitted by the destination operator for the original named input.
pub(crate) fn check<T>(origin: &str, label: &str, expected: &T, actual: &T)
where
    T: Debug + PartialEq,
{
    checked(
        origin,
        label,
        expected,
        actual,
        crate::test_dispatch::report_case,
    );
}

/// A historical receipt can be published only after the named expectation succeeds.
fn checked<T>(origin: &str, label: &str, expected: &T, actual: &T, publish: impl FnOnce(&str, &str))
where
    T: Debug + PartialEq,
{
    assert_eq!(actual, expected, "{origin}: {label}");
    publish(origin, label);
}

#[test]
fn historical_receipts_follow_the_assertion() {
    let mut emitted = Vec::new();
    for (label, expected, actual) in [
        ("value", Ok(19_u32), Ok(19_u32)),
        ("refusal", Err("missing input"), Err("missing input")),
        ("wrong-value", Ok(20_u32), Ok(19_u32)),
        ("wrong-refusal", Err("other"), Err("missing input")),
    ] {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            checked(
                "harness control",
                label,
                &expected,
                &actual,
                |source, name| {
                    assert_eq!(source, "harness control");
                    emitted.push(name.to_owned());
                },
            );
        }));
        assert_eq!(result.is_ok(), expected == actual);
    }
    assert_eq!(emitted, ["value", "refusal"]);
}

use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::collections::operators::interface::OperatorsItem;
use crate::{
    OperatorCall, OperatorCatalog as _, OperatorCatalogService, OperatorFault, OperatorName,
};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

/// Expected new columns following the entire input schema, in declaration order.
pub(crate) fn appended(fields: &[(&str, CellKind)]) -> Shape {
    let input = crate::test_operations::schema();
    input
        .as_ref()
        .iter()
        .cloned()
        .chain(fields.iter().map(|(name, kind)| ShapeColumn {
            name: (*name).to_owned().into(),
            kind: *kind,
        }))
        .collect::<Vec<_>>()
        .into()
}

/// An output with no implicit input columns.
pub(crate) fn projected(fields: &[(&str, CellKind)]) -> Shape {
    fields
        .iter()
        .map(|(name, kind)| ShapeColumn {
            name: (*name).to_owned().into(),
            kind: *kind,
        })
        .collect::<Vec<_>>()
        .into()
}

/// The result of binding the authored fixture before reading a row.
pub(crate) enum Recipe {
    /// No additional state.
    Read,
    /// Ordered input ordinals.
    Columns(&'static [u32]),
    /// Compiled lowercase matcher.
    Pattern,
    /// One layer containing the fixture's spelling.
    Ranks,
    /// A single interned literal.
    Rows,
}

/// Each test chooses its own variant and factory independently of catalog dispatch.
macro_rules! sample {
    ($variant:ident, $factory:path) => {
        |call| match call {
            crate::OperatorCall::$variant(arguments) => Some($factory(arguments)),
            _ => None,
        }
    };
}
pub(crate) use sample;

/// Authored calls and a malformed literal row for the negative preparation check.
pub(crate) struct OperatorCalls {
    valid: Vec<OperatorCall>,
    invalid: OperatorCall,
}

pub(crate) fn operator_calls() -> OperatorCalls {
    let mut calls = crate::test_operations::calls();
    // Preserve the repeated first input after the reordered right-hand side.
    for call in &mut calls {
        if let OperatorCall::Union(union) = call {
            union.extra.push(union.left);
        }
    }
    let invalid = OperatorCall::Rows(
        crate::RowsArguments {
            columns: vec!["key".to_owned().into()],
            rows: vec![crate::ConstantRow { cells: Vec::new() }],
        }
        .into(),
    );
    OperatorCalls {
        valid: calls,
        invalid,
    }
}

/// Exercise the concrete item's entire typed interface before issuing a test receipt.
pub(crate) fn check_operator<'a, T>(
    calls: &'a OperatorCalls,
    sample: fn(&'a OperatorCall) -> Option<T>,
    expected: OperatorName,
    sources: &[usize],
    output: Shape,
    recipe: Recipe,
) where
    T: OperatorsItem,
{
    let mut selected = calls
        .valid
        .iter()
        .filter_map(|call| sample(call).map(|item| (call, item)));
    let (call, subject) = selected
        .next()
        .expect("one authored fixture for this member");
    assert!(selected.next().is_none(), "ambiguous authored fixture");
    let kit = instrumentation::recording::Recorder::default();
    let catalog = OperatorCatalogService::new(crate::OperatorItems::all(), kit.clone());
    assert_eq!(subject.name(), expected, "concrete operator identity");
    assert_eq!(catalog.name(call), expected);
    let ids = crate::StepInputs(sources.iter().copied().map(Into::into).collect());
    assert_eq!(subject.inputs(), ids, "ordered producer references");
    assert_eq!(catalog.inputs(call), ids);
    let input = crate::test_operations::schema();
    let count = if expected == OperatorName::Base {
        1
    } else {
        sources.len()
    };
    let reversed = Shape::from(input.as_ref().iter().rev().cloned().collect::<Vec<_>>());
    let mut shapes = vec![&input; count];
    if let Some(right) = shapes.get_mut(1) {
        *right = &reversed;
    }
    assert_eq!(subject.shape(&shapes).as_ref(), Ok(&output));
    assert_eq!(catalog.shape(call, &shapes), Ok(output));
    let dictionaries = ryo_symbols::factory::new(kit.clone());
    let mut symbols = dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let binder = crate::test_worker::kernels(dictionaries, kit.clone());
    let selection = subject.prepare(&shapes).expect("selected operator");
    let bound = binder
        .bind_selected(selection, &mut symbols)
        .expect("valid operator binding");
    check_recipe(recipe, &bound.as_ref().data, &symbols);
    if expected == OperatorName::Rows {
        let malformed = sample(&calls.invalid).expect("malformed rows fixture");
        let short_row = malformed.prepare(&[]).expect("selected malformed rows");
        assert_eq!(
            binder
                .bind_selected(short_row, &mut symbols)
                .expect_err("short row"),
            OperatorFault::LiteralRowWidth
        );
    } else {
        assert_eq!(subject.shape(&[]), Err(OperatorFault::MissingInput));
        assert_eq!(catalog.shape(call, &[]), Err(OperatorFault::MissingInput));
    }
    let snapshot = kit.snapshot().expect("balanced schema requests");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let requests = if expected == OperatorName::Rows { 1 } else { 2 };
    assert_eq!(points["operators.catalog.shape"].calls, requests);
    ryo_replay::report::contract_subject(
        std::any::type_name_of_val(&check_operator::<T>),
        &subject,
    );
}

/// Inspect prepared values independently of catalog dispatch and execution.
fn check_recipe(
    expected: Recipe,
    bound: &BoundOperation,
    symbols: &ryo_symbols::intern::types::Dictionary,
) {
    match (expected, bound) {
        (Recipe::Read, BoundOperation::Read) => {}
        (Recipe::Columns(indices), BoundOperation::Columns(actual)) => {
            assert_eq!(
                actual.iter().copied().map(u32::from).collect::<Vec<_>>(),
                indices
            );
        }
        (Recipe::Pattern, BoundOperation::Pattern(Ok(pattern))) => {
            assert_eq!(pattern.as_str(), "[a-z]+");
            assert!(pattern.is_match(b"42name"));
            assert!(!pattern.is_match(b"AB12"));
        }
        (Recipe::Ranks, BoundOperation::Ranks(Ok(layers))) => {
            assert_eq!(layers.0.len(), 1);
            assert_eq!(
                layers.0.get(b"django/ModelQuery".as_slice()),
                Some(&0_u64.into())
            );
        }
        (Recipe::Rows, BoundOperation::Rows(rows)) => {
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].len(), 1);
            assert_eq!(&symbols[rows[0][0]], b"key", "selected row spelling");
        }
        (_, other) => panic!("unexpected prepared recipe {other:?}"),
    }
}

#[test]
fn compatible_arguments_cannot_substitute_another_operator() {
    let failure = std::panic::catch_unwind(|| {
        check_operator(
            &operator_calls(),
            sample!(
                GroupMax,
                crate::operator_catalog::collections::operators::group_max::factory::new
            ),
            OperatorName::GroupMin,
            &[0],
            crate::test_operations::schema(),
            Recipe::Read,
        );
    })
    .expect_err("GroupMax cannot witness GroupMin");
    assert!(
        failure
            .downcast_ref::<String>()
            .expect("identity mismatch")
            .contains("concrete operator identity")
    );
}

#[test]
fn union_rejects_the_right_sources_in_the_wrong_order() {
    let failure = std::panic::catch_unwind(|| {
        check_operator(
            &operator_calls(),
            sample!(
                Union,
                crate::operator_catalog::collections::operators::union::factory::new
            ),
            OperatorName::Union,
            &[1, 0, 0],
            crate::test_operations::schema(),
            Recipe::Columns(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        );
    })
    .expect_err("written order must be preserved");
    assert!(
        failure
            .downcast_ref::<String>()
            .expect("source order mismatch")
            .contains("ordered producer references")
    );
}

use crate::compare::collections::functions::interface::{
    FunctionInput, FunctionKind, FunctionResult, FunctionsItem, PredicateInput,
};
use crate::compare::interface::ScalarDispatchServicePort as _;
use crate::compare::service::{ScalarFunctions, holds};
use crate::compare::types::MadeText;
use crate::{Function, PredicateOutcome};

/// Independent arguments and expected answers supplied by the member test.
pub(crate) enum ScalarCase<'a> {
    /// The predicate must accept and reject distinct subjects for one bound value.
    Predicate {
        /// Right-hand operand to bind once.
        right: &'a [u8],
        /// Matching subjects.
        accepted: &'a [&'a [u8]],
        /// Nonmatching subjects.
        rejected: &'a [&'a [u8]],
    },
    /// Exact bytes expected after writing over a reused buffer.
    Text {
        /// Actual operands in authored order.
        operands: &'a [&'a [u8]],
        /// Required output bytes.
        expected: &'a [u8],
    },
}

/// Use a recorder directly as the observer for the independent member invocation.
impl crate::operator_catalog::concepts::observation::interface::ObservationServicePort
    for instrumentation::recording::Recorder
{
    type Kit = Self;
    fn operation_observer(&self) -> &Self::Kit {
        self
    }
}

/// Check the public binder against the independent scalar vocabulary, including
/// text makers whose attempted use as predicates must still be observed.
fn check_scalar_registration(name: Function, case: &ScalarCase<'_>, module: &str) {
    use crate::Compare as _;
    use crate::compare::collections::functions::interface::PredicateMode;
    let (member, mode) = match name {
        Function::Camel => ("camel", PredicateMode::Direct),
        Function::Concat => ("concat", PredicateMode::Direct),
        Function::EndsWith => ("ends_with", PredicateMode::Direct),
        Function::FloatTextGreaterOrEqual => ("float_text_gte", PredicateMode::TextOnly),
        Function::GlobAny => ("glob_any", PredicateMode::Patterns),
        Function::IntegerSuccessor => ("integer_successor", PredicateMode::Direct),
        Function::Kebab => ("kebab", PredicateMode::Direct),
        Function::Lower => ("lower", PredicateMode::Direct),
        Function::Matches => ("matches", PredicateMode::Pattern),
        Function::NaturalLess => ("natural_lt", PredicateMode::Direct),
        Function::NumericGreaterOrEqual => ("numeric_gte", PredicateMode::Direct),
        Function::Pascal => ("pascal", PredicateMode::Direct),
        Function::Snake => ("snake", PredicateMode::Direct),
        Function::StartsWith => ("starts_with", PredicateMode::Direct),
    };
    assert_eq!(
        module,
        format!("ryo_operators::compare::collections::functions::{member}::item")
    );
    assert_eq!(PredicateMode::from(name), mode);
    let kit = instrumentation::recording::Recorder::default();
    let binder = crate::CompareService::new(crate::FunctionItems::all(), kit.clone());
    match case {
        ScalarCase::Predicate {
            right,
            accepted,
            rejected,
        } => {
            assert_eq!(FunctionKind::from(name), FunctionKind::Predicate);
            let bound = binder.bind(name, (*right).into()).expect("predicate binds");
            for &subject in *accepted {
                assert_eq!(holds(&bound, subject.into()), PredicateOutcome::Holds);
            }
            for &subject in *rejected {
                assert_eq!(holds(&bound, subject.into()), PredicateOutcome::Fails);
            }
        }
        ScalarCase::Text { .. } => {
            assert_eq!(FunctionKind::from(name), FunctionKind::MakeText);
            assert!(matches!(
                binder.bind(name, b"x".as_slice().into()),
                Err(OperatorFault::WrongTest)
            ));
        }
    }
    let snapshot = kit.snapshot().expect("balanced binding observation");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let point = format!("operators.compare.bind.{member}");
    assert_eq!(points[point.as_str()].calls, 1);
    if matches!(case, ScalarCase::Predicate { .. }) {
        let member_bind = format!("{module}::bind");
        assert_eq!(points[member_bind.as_str()].calls, 1);
        if name == Function::GlobAny {
            let alternatives = ["*.rs".to_owned().into(), "*.py".to_owned().into()];
            let list = binder
                .bind_globs(&alternatives)
                .expect("two glob alternatives");
            for (text, expected) in [
                ("main.rs", PredicateOutcome::Holds),
                ("main.py", PredicateOutcome::Holds),
                ("main.c", PredicateOutcome::Fails),
            ] {
                assert_eq!(holds(&list, text.as_bytes().into()), expected);
            }
            let observed = kit.snapshot().expect("balanced list binding");
            let calls = &observed.threads[&std::thread::current().id()].points;
            assert_eq!(calls[point.as_str()].calls, 2);
            assert_eq!(calls[member_bind.as_str()].calls, 2);
        }
    }
}

/// Run the historical spelling cases through the configured member, retaining
/// the same destination between calls so stale bytes are observable.
pub(crate) fn render_spelling<'a>(
    item: &impl FunctionsItem,
    inputs: &[&str],
    output: &'a mut MadeText,
) -> &'a str {
    let operands = inputs
        .iter()
        .map(|input| input.as_bytes().into())
        .collect::<Vec<_>>();
    let result = item
        .apply(FunctionInput::Write(&operands, output))
        .expect("valid scalar inputs");
    assert!(matches!(result, FunctionResult::Written));
    std::str::from_utf8(&output.0).expect("valid spelling")
}

/// Exercise the member directly and via the production scalar dispatch table.
pub(crate) fn check_function<T>(
    subject: &T,
    kit: &instrumentation::recording::Recorder,
    name: Function,
    case: &ScalarCase<'_>,
) where
    T: FunctionsItem,
{
    let functions = ScalarFunctions::new(crate::FunctionItems::all(), kit.clone());
    let registered = functions.scalar_function(name).expect("valid registration");
    assert_eq!(registered, name);
    let (module, _) = std::any::type_name::<T>()
        .split('<')
        .next()
        .expect("member type")
        .rsplit_once("::")
        .expect("scalar owner");
    assert_eq!(T::NAME, name);
    check_scalar_registration(name, case, module);
    for direct in [true, false] {
        let apply = |input: FunctionInput<'_>| {
            if direct {
                subject.apply(input)
            } else {
                functions.apply(registered, input)
            }
        };
        let (method, calls) = match (case, FunctionKind::from(name)) {
            (
                ScalarCase::Predicate {
                    right,
                    accepted,
                    rejected,
                },
                FunctionKind::Predicate,
            ) => {
                let FunctionResult::Bound(comparison) =
                    apply(FunctionInput::Bind(PredicateInput::Single((*right).into())))
                        .expect("valid predicate")
                else {
                    panic!("expected comparison")
                };
                assert!(!accepted.is_empty() && !rejected.is_empty());
                for (inputs, expected) in [
                    (accepted, PredicateOutcome::Holds),
                    (rejected, PredicateOutcome::Fails),
                ] {
                    for &input in *inputs {
                        assert_eq!(
                            holds(&comparison, input.into()),
                            expected,
                            "{name:?} on {input:?}"
                        );
                    }
                }
                if name == Function::Matches {
                    let error = apply(FunctionInput::Bind(PredicateInput::Single(
                        b"[".as_slice().into(),
                    )))
                    .expect_err("unterminated pattern");
                    assert!(matches!(
                        error,
                        OperatorFault::InvalidPattern(fault) if fault.pattern.as_ref() == "["
                    ));
                    ("bind", 2)
                } else {
                    ("bind", 1)
                }
            }
            (ScalarCase::Text { operands, expected }, FunctionKind::MakeText) => {
                let mut scratch = MadeText(b"previous value".to_vec());
                let input = operands.iter().copied().map(Into::into).collect::<Vec<_>>();
                assert!(matches!(
                    apply(FunctionInput::Write(&input, &mut scratch)),
                    Ok(FunctionResult::Written)
                ));
                assert_eq!(scratch.0, *expected);
                if name == Function::Concat {
                    assert!(matches!(
                        apply(FunctionInput::Write(&[], &mut scratch)),
                        Ok(FunctionResult::Written)
                    ));
                    assert_eq!(scratch.0, Vec::<u8>::new());
                } else {
                    assert!(matches!(
                        apply(FunctionInput::Write(&[], &mut scratch)),
                        Err(OperatorFault::WrongBinding)
                    ));
                }
                assert_eq!(
                    functions
                        .bind_literal(name, b"x".as_slice().into())
                        .expect_err("a writer is not a predicate"),
                    OperatorFault::WrongTest
                );
                ("write", 2)
            }
            _ => panic!("unexpected scalar capability for {name:?}"),
        };
        let snapshot = kit.snapshot().expect("balanced scalar calls");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let key = format!("{module}::{method}");
        assert_eq!(
            points[key.as_str()].calls,
            if direct { calls } else { 2 * calls }
        );
    }
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check_function::<T>), subject);
}
