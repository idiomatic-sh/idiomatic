//! Literal binding across original scalar domains.
use super::service::{CompareService, holds};
use crate::{Compare as _, Function, OperatorFault, PredicateOutcome};
use instrumentation::Off;
#[test]
fn text_maker_refused_as_a_test() {
    let compare = CompareService::new(Off);
    for function in [
        Function::Camel,
        Function::Concat,
        Function::Kebab,
        Function::Lower,
        Function::Pascal,
        Function::Snake,
    ] {
        assert!(matches!(
            compare.bind(function, b"a".as_slice().into()),
            Err(OperatorFault::WrongTest)
        ));
    }
    assert!(matches!(
        compare.bind(Function::Matches, b"[".as_slice().into()),
        Err(OperatorFault::InvalidPattern { .. })
    ));
    let globs = compare
        .bind_globs(&["a{b,c}*".to_owned().into(), "**/?.txt".to_owned().into()])
        .expect("compile glob alternatives");
    for (input, expected) in [
        ("ac/next", PredicateOutcome::Holds),
        ("é.txt", PredicateOutcome::Holds),
        ("none", PredicateOutcome::Fails),
    ] {
        assert_eq!(holds(&globs, input.as_bytes().into()), expected);
    }
}
#[test]
fn comparison_laws() {
    use PredicateOutcome::{Fails, Holds};
    let service = CompareService::new(Off);
    for (function, left, right, expected) in [
        (Function::Matches, "planet", "an", Holds),
        (Function::EndsWith, "abc", "b", Fails),
        (Function::StartsWith, "λx", "λ", Holds),
        (Function::IntegerSuccessor, "9_999", "10000", Holds),
        (Function::IntegerSuccessor, "1.0", "2", Fails),
        (Function::FloatTextGreaterOrEqual, "inf", "-1", Fails),
        (Function::FloatTextGreaterOrEqual, " 2 ", "1", Holds),
        (Function::NumericGreaterOrEqual, "1_000", "200", Holds),
        (Function::NaturalLess, "x 9", "x10", Holds),
        (Function::NaturalLess, "x09", "x2", Holds),
    ] {
        let bound = service
            .bind(function, right.as_bytes().into())
            .expect("bound comparison");
        assert_eq!(holds(&bound, left.as_bytes().into()), expected);
    }
}

/// Unbounded addition supplies an independent oracle at the signed carry boundary.
#[test]
fn integer_successor_case_table() {
    let service = CompareService::new(Off);
    for left in [i128::MIN, 0, i128::MAX - 1, i128::MAX] {
        let one = num_bigint::BigInt::from(1_u8);
        let successor = (num_bigint::BigInt::from(left) + one).to_string();
        let bound = service
            .bind(Function::IntegerSuccessor, successor.as_bytes().into())
            .expect("bound right integer");
        let result = holds(&bound, left.to_string().as_bytes().into());
        assert_eq!(
            result,
            if left == i128::MAX {
                PredicateOutcome::Fails
            } else {
                PredicateOutcome::Holds
            }
        );
    }
}
/// The prepared regex is read twice from a single binding, as the original caller did.
#[test]
fn domain_patterns_service_test_succeeds() {
    let compare = CompareService::new(Off);
    let pattern = compare
        .bind(
            Function::Matches,
            b"(?i)^ *noqa: *E722(?:[, ]|$)".as_slice().into(),
        )
        .expect("valid regular expression");
    for (label, text, expected) in [
        (
            "case_insensitive_directive_word_boundary",
            " NOQA: E722, F401",
            PredicateOutcome::Holds,
        ),
        (
            "code_prefix_is_not_a_code",
            "noqa: E7220",
            PredicateOutcome::Fails,
        ),
    ] {
        assert_eq!(holds(&pattern, text.as_bytes().into()), expected);
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/patterns/service_test.rs",
            label,
            &expected,
            &holds(&pattern, text.as_bytes().into()),
        );
    }
}
#[test]
fn domain_patterns_service_test_refuses() {
    let compare = CompareService::new(Off);
    let actual = matches!(
        compare.bind(Function::Matches, b"[".as_slice().into()),
        Err(OperatorFault::InvalidPattern { .. })
    );
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/patterns/service_test.rs",
        "invalid_pattern_is_a_failure",
        &true,
        &actual,
    );
}

mod comparators;
mod matching;
mod numbers;
