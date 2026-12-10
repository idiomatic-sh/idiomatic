//! Proves how a command ended: each `Outcome` and its exit code, and each error's class.

use super::{ExitStatus, Outcome};

/// A command that did its job ends with exit code 0.
#[test]
fn success_succeeds_with_exit_code_zero() {
    assert_eq!(
        Outcome::Success.code(),
        ExitStatus(0_u8),
        "Success maps to exit status 0"
    );
}

/// A command that refused its input or reached a negative verdict ends with exit code 1.
#[test]
fn failure_refuses_with_exit_code_one() {
    assert_eq!(
        Outcome::Failure.code(),
        ExitStatus(1_u8),
        "Failure maps to exit status 1"
    );
}

/// A command that could not run ends with exit code 2.
#[test]
fn error_refuses_with_exit_code_two() {
    assert_eq!(
        Outcome::Error.code(),
        ExitStatus(2_u8),
        "Error maps to exit status 2"
    );
}

/// Each ending has an exit code of its own, so a caller can tell them apart.
#[test]
fn outcomes_succeed_with_distinct_exit_codes() {
    let codes = [Outcome::Success, Outcome::Failure, Outcome::Error].map(|each| each.code().0);
    assert_eq!(codes, [0_u8, 1_u8, 2_u8], "distinct exit codes 0, 1, 2");
}
