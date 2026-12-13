//! Check a historical operator observation before emitting its ledger receipt.
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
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
use ryo_table::{CellKind, Shape, ShapeColumn, table::service::columns};

/// Expected new columns following the entire input schema, in declaration order.
pub(crate) fn appended(fields: &[(&str, CellKind)]) -> Shape {
    let input = crate::test_operations::schema();
    columns(&input)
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

/// Select a typed fixture by its call variant, independently of the catalog's dispatch.
pub(crate) trait OperatorFixture: OperatorsItem {
    /// The variant's authored arguments, only for its own implementation.
    fn sample(call: &OperatorCall) -> Option<&Self::Arguments>;
}

/// The closed collection binds each concrete type to exactly one variant.
/// No separate list can pair an item with its sibling's input.
macro_rules! fixture_arguments {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        $(
            impl OperatorFixture for crate::operator_catalog::collections::operators::$module::item::$variant {
                fn sample(call: &OperatorCall) -> Option<&Self::Arguments> {
                    if let OperatorCall::$variant(args) = call {
                        Some(args)
                    } else {
                        None
                    }
                }
            }
        )+
    };
}
crate::operator_catalog::schema::collection!(fixture_arguments);

/// Exercise the concrete item's entire typed interface before issuing a test receipt.
pub(crate) fn check_operator<T>(
    subject: &T,
    expected: OperatorName,
    sources: &[usize],
    output: Shape,
    recipe: Recipe,
) where
    T: OperatorFixture,
{
    let mut calls = crate::test_operations::calls();
    // Preserve the repeated first input after the reordered right-hand side.
    for call in &mut calls {
        if let OperatorCall::Union(union) = call {
            union.extra.push(union.left);
        }
    }
    let mut selected = calls
        .iter()
        .filter_map(|call| T::sample(call).map(|args| (call, args)));
    let (call, args) = selected
        .next()
        .expect("one authored fixture for this member");
    assert!(selected.next().is_none(), "ambiguous authored fixture");
    let kit = instrumentation::recording::Recorder::default();
    let catalog = OperatorCatalogService::new(crate::OperatorItems::all(), kit.clone());
    assert_eq!(T::NAME, expected, "concrete operator identity");
    assert_eq!(catalog.name(call), expected);
    let ids = crate::StepInputs(sources.iter().copied().map(Into::into).collect());
    assert_eq!(subject.inputs(args), ids, "ordered producer references");
    assert_eq!(catalog.inputs(call), ids);
    let input = crate::test_operations::schema();
    let count = if expected == OperatorName::Base {
        1
    } else {
        sources.len()
    };
    let reversed = Shape::from(columns(&input).iter().rev().cloned().collect::<Vec<_>>());
    let mut shapes = vec![&input; count];
    if let Some(right) = shapes.get_mut(1) {
        *right = &reversed;
    }
    assert_eq!(subject.shape(args, &shapes).as_ref(), Ok(&output));
    assert_eq!(catalog.shape(call, &shapes), Ok(output));
    let mut symbols =
        DictionaryFactory::new(kit.clone()).layer(&ryo_symbols::FrozenDictionary::default());
    let bound = subject
        .prepare(args, &shapes, &mut symbols)
        .expect("valid operator binding");
    check_recipe(recipe, bound, &symbols);
    if expected == OperatorName::Rows {
        let invalid = OperatorCall::Rows(
            crate::RowsArguments {
                columns: vec!["key".to_owned().into()],
                rows: vec![crate::ConstantRow { cells: Vec::new() }],
            }
            .into(),
        );
        let bad_args = T::sample(&invalid).expect("literal rows");
        assert_eq!(
            subject
                .prepare(bad_args, &[], &mut symbols)
                .expect_err("short row"),
            OperatorFault::LiteralRowWidth
        );
    } else {
        assert_eq!(subject.shape(args, &[]), Err(OperatorFault::MissingInput));
        assert_eq!(catalog.shape(call, &[]), Err(OperatorFault::MissingInput));
    }
    let snapshot = kit.snapshot().expect("balanced schema requests");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let requests = if expected == OperatorName::Rows { 1 } else { 2 };
    assert_eq!(points["operators.catalog.shape"].calls, requests);
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check_operator::<T>), subject);
}

/// Inspect prepared values independently of catalog dispatch and execution.
fn check_recipe(expected: Recipe, bound: BoundOperation, symbols: &impl ryo_symbols::Lookup) {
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
            assert_eq!(<&[u8]>::from(symbols.text(rows[0][0])), b"key");
        }
        (_, other) => panic!("unexpected prepared recipe {other:?}"),
    }
}

#[test]
fn compatible_arguments_cannot_substitute_another_operator() {
    let failure = std::panic::catch_unwind(|| {
        check_operator(
            &crate::operator_catalog::collections::operators::group_max::item::GroupMax,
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
            &crate::operator_catalog::collections::operators::union::item::Union,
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
    FunctionKind, FunctionOperation, FunctionsItem,
};
use crate::compare::service::{ScalarFunctions, holds};
use crate::compare::types::MadeText;
use crate::run::types::OperatorsPoint;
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

/// Exercise the member directly and via the production scalar dispatch table.
pub(crate) fn check_function<T>(subject: &T, name: Function, case: &ScalarCase<'_>)
where
    T: FunctionsItem,
{
    use instrumentation::recording::Recorder;
    assert_eq!(T::NAME, name);
    assert_eq!(T::POINT, OperatorsPoint::Bind(name));
    assert!(T::KIND == FunctionKind::from(name));
    let registered = ScalarFunctions::new(crate::FunctionItems::all(), Recorder::default())
        .scalar_function(name)
        .expect("valid registration");
    assert_eq!(registered.name, name);
    assert_eq!(registered.point, T::POINT);
    let (module, _) = std::any::type_name::<T>()
        .rsplit_once("::")
        .expect("scalar owner");
    for operation in [subject.operation(), registered.operation] {
        let kit = Recorder::default();
        let functions = ScalarFunctions::new(crate::FunctionItems::all(), kit.clone());
        let (method, calls) = match (case, operation, T::KIND) {
            (
                ScalarCase::Predicate {
                    right,
                    accepted,
                    rejected,
                },
                FunctionOperation::Predicate(bind),
                FunctionKind::Predicate,
            ) => {
                let comparison = bind(
                    &functions,
                    crate::compare::collections::functions::interface::PredicateInput::Single(
                        (*right).into(),
                    ),
                )
                .expect("valid predicate");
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
                    let error = bind(
                        &functions,
                        crate::compare::collections::functions::interface::PredicateInput::Single(
                            b"[".as_slice().into(),
                        ),
                    )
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
            (
                ScalarCase::Text { operands, expected },
                FunctionOperation::MakeText(write),
                FunctionKind::MakeText,
            ) => {
                let mut scratch = MadeText(b"previous value".to_vec());
                let input = operands.iter().copied().map(Into::into).collect::<Vec<_>>();
                write(&functions, &input, &mut scratch).expect("text operands");
                assert_eq!(scratch.0, *expected);
                if name == Function::Concat {
                    write(&functions, &[], &mut scratch).expect("empty concatenation");
                    assert_eq!(scratch.0, Vec::<u8>::new());
                } else {
                    assert_eq!(
                        write(&functions, &[], &mut scratch),
                        Err(OperatorFault::WrongBinding)
                    );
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
        assert_eq!(points[key.as_str()].calls, calls);
    }
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check_function::<T>), subject);
}
