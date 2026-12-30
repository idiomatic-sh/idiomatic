//! Table-driven test runner shared across `*_test.rs` unit suites.

use core::panic::AssertUnwindSafe;
use std::fmt::Debug;

/// Outcome class expected for a test case row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// The operation completes and returns the expected value.
    Succeeds,
    /// The input is refused with the expected error variant.
    Refuses,
}

/// Expected value or error for a test case row.
#[derive(Debug)]
pub(crate) enum Expect<V, E> {
    /// Expected `Ok` value compared by equality.
    Value(V),
    /// Expected `Err` value compared by equality.
    Error(E),
}

/// Human-readable label for a test case row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaseName(pub &'static str);

/// One row of a test case table.
#[derive(Debug)]
pub(crate) struct Case<I, V, E> {
    /// Descriptive case name.
    pub name: CaseName,
    /// Expected outcome word.
    pub word: Word,
    /// Case input constructor.
    pub input: fn() -> I,
    /// Expected value or error.
    pub expect: Expect<V, E>,
}

/// Execute all rows matching `word` through `subject` and assert every expectation.
///
/// # Panics
///
/// Panics if no rows match `word`, if any subject panics, or if any case fails its expectation.
pub(crate) fn run<I, V, E>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> Result<V, E>)
where
    V: PartialEq + Debug,
    E: PartialEq + Debug,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row has the case word {word:?}"
    );
    let mut failed: Vec<String> = Vec::new();
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = matches!(
            (case.word, &case.expect),
            (Word::Succeeds, Expect::Value(_)) | (Word::Refuses, Expect::Error(_))
        );
        if !kind_matches {
            failed.push(format!(
                "{}: a {:?} row expects the wrong kind\n",
                case.name.0, case.word
            ));
            continue;
        }
        let Ok(answer) = std::panic::catch_unwind(AssertUnwindSafe(|| subject((case.input)())))
        else {
            failed.push(format!("{}: the subject panicked\n", case.name.0));
            continue;
        };
        let met = match (&case.expect, &answer) {
            (Expect::Value(expected), Ok(actual)) => expected == actual,
            (Expect::Error(expected), Err(actual)) => expected == actual,
            _ => false,
        };
        if !met {
            failed.push(format!(
                "{}: expected {:?}, answered {:?}\n",
                case.name.0, case.expect, answer
            ));
        }
    }
    assert!(
        failed.is_empty(),
        "{} row(s) of {word:?} failed:\n{}",
        failed.len(),
        failed.concat()
    );
}
