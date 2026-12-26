//! Test case runner verifying typed rows against provider subjects.

use core::panic::AssertUnwindSafe;
use std::fmt::Debug;

/// Outcome classification of a test row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// Subject succeeds and returns the expected value.
    Succeeds,
    /// Subject refuses and returns the expected error.
    Refuses,
}

/// Expected outcome of a test row.
#[derive(Debug)]
pub(crate) enum Expect<V, E> {
    /// Expected return value.
    Value(V),
    /// Expected error value.
    Error(E),
}

/// Human-readable name for a test row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaseName(pub(crate) &'static str);

/// Single data-driven test case.
#[derive(Debug)]
pub(crate) struct Case<I, V, E> {
    /// Case identifier.
    pub(crate) name: CaseName,
    /// Case classification.
    pub(crate) word: Word,
    /// Input builder.
    pub(crate) input: fn() -> I,
    /// Expected result.
    pub(crate) expect: Expect<V, E>,
}

/// Run all rows matching `word` and assert every expectation.
///
/// # Panics
///
/// Panics if no row matches `word` or if any row deviates from its expectation.
pub(crate) fn run<I, V, E>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> Result<V, E>)
where
    V: PartialEq + Debug,
    E: PartialEq + Debug,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row matches word {word:?}"
    );
    let mut failed: Vec<String> = Vec::new();
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = matches!(
            (case.word, &case.expect),
            (Word::Succeeds, Expect::Value(_)) | (Word::Refuses, Expect::Error(_))
        );
        if !kind_matches {
            failed.push(format!("{}: mismatched expectation kind\n", case.name.0));
            continue;
        }
        let Ok(answer) = std::panic::catch_unwind(AssertUnwindSafe(|| subject((case.input)())))
        else {
            failed.push(format!("{}: subject panicked\n", case.name.0));
            continue;
        };
        let met = match (&case.expect, &answer) {
            (Expect::Value(expected), Ok(actual)) => expected == actual,
            (Expect::Error(expected), Err(actual)) => expected == actual,
            (Expect::Value(_), Err(_)) | (Expect::Error(_), Ok(_)) => false,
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
