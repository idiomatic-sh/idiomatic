//! Signed build-139 scalar results for the complete migrated numeric operand sets.
#![cfg(test)]
use crate::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::FunctionItems, compare::types::PredicateOutcome,
};
use instrumentation::Off;

const ORIGINAL: &str = "crates/ryo/crates/operators/src/domain/numeric_values/service_test.rs";

#[test]
fn integer_float_and_wide_mixed_ordering_is_exact() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::NumericGreaterOrEqual, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        ("0", "-0", [true, true]),
        ("0", "-0.0", [true, true]),
        ("1", "1.0", [true, true]),
        ("-2", "-1", [false, true]),
        (
            "100000000000000000000",
            "99999999999999999999",
            [true, true],
        ),
        ("9007199254740993", "9007199254740992", [true, true]),
        ("9007199254740993", "9007199254740992.0", [true, true]),
        ("-9007199254740993", "-9007199254740992.0", [true, true]),
        (
            "18446744073709551615",
            "1.8446744073709552e19",
            [true, true],
        ),
        (
            "18446744073709551617",
            "1.8446744073709552e19",
            [true, true],
        ),
        (
            "340282366920938463463374607431768211455",
            "3.402823669209385e38",
            [true, true],
        ),
        (
            "340282366920938463463374607431768211456",
            "3.402823669209385e38",
            [true, true],
        ),
        (
            "340282366920938463463374607431768211457",
            "3.402823669209385e38",
            [true, true],
        ),
        (
            "-340282366920938463463374607431768211457",
            "-3.402823669209385e38",
            [true, true],
        ),
        (
            "340282366920938463463374607431768211456",
            "1.0",
            [true, false],
        ),
        ("0", "5e-324", [false, true]),
        ("1", "5e-324", [true, false]),
        ("-1", "-5e-324", [false, true]),
        ("0", "2.2250738585072014e-308", [false, true]),
        ("1", "0.9999999999999999", [true, false]),
        ("1", "1.0000000000000002", [false, true]),
        ("86400.25", "86400", [true, false]),
        ("86400.25", "86401", [false, true]),
        ("inf", "1.7976931348623157e308", [true, false]),
        (
            "-inf",
            "-99999999999999999999999999999999999",
            [false, true],
        ),
        ("inf", "inf", [true, true]),
        ("-inf", "-inf", [true, true]),
    ];
    for (left, right, expected) in rows {
        let actual = [evaluate(left, right), evaluate(right, left)];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "integer_float_and_wide_mixed_ordering_is_exact",
        &27_usize,
        &rows.len(),
    );
}
#[test]
fn a_wider_integer_than_binary64_orders_against_its_extremes() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::NumericGreaterOrEqual, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        (
            "179769313486231590772930519078902473361797697894230657273430081157732675805500963132708477322407536021120113879871393357658789768814416622492847430639474124377767893424865485276302219601246094119453082952085005768838150682342462881473913110540827237163350510684586298239947245938479716304835356329624224137216",
            "1.7976931348623157e308",
            [true, false],
        ),
        (
            "179769313486231590772930519078902473361797697894230657273430081157732675805500963132708477322407536021120113879871393357658789768814416622492847430639474124377767893424865485276302219601246094119453082952085005768838150682342462881473913110540827237163350510684586298239947245938479716304835356329624224137216",
            "inf",
            [true, true],
        ),
    ];
    for (left, right, expected) in rows {
        let actual = [evaluate(left, right), evaluate(right, left)];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "a_wider_integer_than_binary64_orders_against_its_extremes",
        &2_usize,
        &rows.len(),
    );
}
#[test]
fn nan_never_forms_an_ordered_pair() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::NumericGreaterOrEqual, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        ("NaN", "0", [false, false]),
        ("NaN", "inf", [false, false]),
        ("NaN", "NaN", [false, false]),
    ];
    for (left, right, expected) in rows {
        let actual = [evaluate(left, right), evaluate(right, left)];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "nan_never_forms_an_ordered_pair",
        &3_usize,
        &rows.len(),
    );
}
#[test]
fn existing_whole_numbers_do_not_round_through_float() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::NumericGreaterOrEqual, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        ("9223372036854775807", "9223372036854775807", [true, true]),
        ("9223372036854775807", "9223372036854775808", [true, true]),
        ("9223372036854775807", "9223372036854775808.0", [true, true]),
        ("-9223372036854775808", "-9223372036854775808", [true, true]),
        ("-1", "-1.0", [true, true]),
        ("0", "-1", [true, false]),
    ];
    for (left, right, expected) in rows {
        let actual = [evaluate(left, right), evaluate(right, left)];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "existing_whole_numbers_do_not_round_through_float",
        &6_usize,
        &rows.len(),
    );
}
#[test]
fn integer_successor_preserves_sign_and_precision() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::IntegerSuccessor, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        ("-2", "-1", [true, false, false]),
        ("-1", "0", [true, false, false]),
        ("-0", "1", [true, false, false]),
        ("42", "43", [true, false, false]),
        ("9007199254740992", "9007199254740993", [true, false, false]),
        (
            "9223372036854775807",
            "9223372036854775808",
            [true, false, false],
        ),
        (
            "170141183460469231731687303715884105727",
            "170141183460469231731687303715884105728",
            [false, false, false],
        ),
        (
            "-170141183460469231731687303715884105728",
            "-170141183460469231731687303715884105727",
            [true, false, false],
        ),
    ];
    for (left, right, expected) in rows {
        let actual = [
            evaluate(left, right),
            evaluate(right, left),
            evaluate(left, left),
        ];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "integer_successor_preserves_sign_and_precision",
        &8_usize,
        &rows.len(),
    );
}
#[test]
fn integer_successor_refuses_floats_and_gaps() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::IntegerSuccessor, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        ("1.0", "2", [false, false, false]),
        ("1", "2.0", [false, false, false]),
        ("inf", "2", [false, false, false]),
        ("1", "NaN", [false, false, false]),
        ("42", "44", [false, false, false]),
    ];
    for (left, right, expected) in rows {
        let actual = [
            evaluate(left, right),
            evaluate(right, left),
            evaluate(left, left),
        ];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "integer_successor_refuses_floats_and_gaps",
        &5_usize,
        &rows.len(),
    );
}
#[test]
fn malformed_source_spellings_never_read() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let evaluate = |left: &str, right: &str| {
        service
            .bind(Function::NumericGreaterOrEqual, right.as_bytes().into())
            .is_ok_and(|test| {
                PredicateOutcome::from((&test, left.as_bytes().into())) == PredicateOutcome::Holds
            })
    };
    let rows = [
        ("", "", [false, false]),
        (" 1", " 1", [false, false]),
        ("1 ", "1 ", [false, false]),
        ("+1", "+1", [true, true]),
        ("01", "01", [true, true]),
        ("1_000", "1_000", [true, true]),
        ("0xff", "0xff", [false, false]),
        ("0o10", "0o10", [false, false]),
        ("0b10", "0b10", [false, false]),
        ("1j", "1j", [false, false]),
        ("True", "True", [false, false]),
        ("--1", "--1", [false, false]),
        ("1.", "1.", [true, true]),
        (".5", ".5", [true, true]),
        ("1e", "1e", [false, false]),
        ("1e+", "1e+", [false, false]),
        ("1.0x", "1.0x", [false, false]),
        ("00.0", "00.0", [true, true]),
        ("Infinity", "Infinity", [true, true]),
    ];
    for (left, right, expected) in rows {
        let actual = [evaluate(left, right), evaluate(right, left)];
        assert_eq!(actual, expected, "{left:?} against {right:?}");
    }
    crate::cases::check(
        ORIGINAL,
        "malformed_source_spellings_never_read",
        &19_usize,
        &rows.len(),
    );
}
