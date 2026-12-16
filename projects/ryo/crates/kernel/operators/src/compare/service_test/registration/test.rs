//! Shared registration proof for scalar function contracts.
use crate::compare::collections::functions::interface::{FunctionKind, PredicateMode};
use crate::compare::interface::CompareServicePort as _;
use crate::compare::types::FunctionItems;
use crate::compare::types::{Function, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::recording::Recorder;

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

/// Check the public binder against the independent scalar vocabulary, including
/// text makers whose attempted use as predicates must still be observed.
pub(crate) fn check_scalar_registration(name: Function, case: &ScalarCase<'_>, module: &str) {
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
    let kit = Recorder::default();
    let binder =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone());
    match case {
        ScalarCase::Predicate {
            right,
            accepted,
            rejected,
        } => {
            assert_eq!(FunctionKind::from(name), FunctionKind::Predicate);
            let bound = binder.bind(name, (*right).into()).expect("predicate binds");
            for &subject in *accepted {
                assert_eq!(
                    binder.holds(&bound, subject.into()),
                    PredicateOutcome::Holds
                );
            }
            for &subject in *rejected {
                assert_eq!(
                    binder.holds(&bound, subject.into()),
                    PredicateOutcome::Fails
                );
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
            let alternatives = ["*.one".to_owned().into(), "*.two".to_owned().into()];
            let list = binder
                .bind_globs(&alternatives)
                .expect("two glob alternatives");
            for (text, expected) in [
                ("main.one", PredicateOutcome::Holds),
                ("main.two", PredicateOutcome::Holds),
                ("main.other", PredicateOutcome::Fails),
            ] {
                assert_eq!(binder.holds(&list, text.as_bytes().into()), expected);
            }
            let observed = kit.snapshot().expect("balanced list binding");
            let calls = &observed.threads[&std::thread::current().id()].points;
            assert_eq!(calls[point.as_str()].calls, 2);
            assert_eq!(calls[member_bind.as_str()].calls, 2);
        }
    }
}

#[test]
fn binding_reports_the_compiler_call_to_the_root_recorder() {
    let kit = Recorder::default();
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone());
    let compiled = service
        .bind(Function::Matches, b"^go$".as_slice().into())
        .expect("valid regex");
    assert_eq!(
        service.holds(&compiled, b"go".as_slice().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.holds(&compiled, b"gone".as_slice().into()),
        PredicateOutcome::Fails
    );
    let snapshot = kit.snapshot().expect("all binding scopes close");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points
            .get("ryo_operators::compare::collections::functions::matches::item::bind")
            .map(|point| point.calls),
        Some(1)
    );
}
