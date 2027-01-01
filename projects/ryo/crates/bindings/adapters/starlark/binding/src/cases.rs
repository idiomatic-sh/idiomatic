//! Shared unit-case runner for `idiomatic-sh-ryo-binding-starlark-runtime` tests.

use std::fmt::Debug;
use std::panic::{self, AssertUnwindSafe};

/// The case word of a test row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// The operation completes and returns the expected value.
    Succeeds,
    /// The input is refused with the expected error variant.
    Refuses,
    /// A dependency fails and its failure becomes the expected error variant.
    Fails,
}

/// Expected outcome of a test row.
#[derive(Debug)]
pub(crate) enum Expect<V, E> {
    /// Expected success value compared in full by equality.
    Value(fn() -> V),
    /// Expected error value compared in full by equality.
    Error(fn() -> E),
}

/// Human-readable label for a test case row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaseName(pub(crate) &'static str);

/// One declarative unit-test row.
#[derive(Debug)]
pub(crate) struct Case<I, V, E> {
    /// Short name describing what the case proves.
    pub(crate) name: CaseName,
    /// Case classification word.
    pub(crate) word: Word,
    /// Input builder for the case.
    pub(crate) input: fn() -> I,
    /// Expected result builder for the case.
    pub(crate) expect: Expect<V, E>,
}

/// Execute every row matching `word` through `subject` and assert its exact expectation.
///
/// # Panics
/// Panics when no row matches `word`, when a row's expectation kind mismatches its word,
/// or when any row fails or panics.
pub(crate) fn run<I, V, E>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> Result<V, E>)
where
    V: PartialEq + Debug,
    E: PartialEq + Debug,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row has the case word {word:?}"
    );
    let mut failed = Vec::new();
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = match (case.word, &case.expect) {
            (Word::Succeeds, Expect::Value(_))
            | (Word::Refuses | Word::Fails, Expect::Error(_)) => true,
            (Word::Succeeds, Expect::Error(_))
            | (Word::Refuses | Word::Fails, Expect::Value(_)) => false,
        };
        if !kind_matches {
            failed.push(format!(
                "{}: a {:?} row expects the wrong kind\n",
                case.name.0, case.word
            ));
            continue;
        }
        let Ok(answer) = panic::catch_unwind(AssertUnwindSafe(|| subject((case.input)()))) else {
            failed.push(format!("{}: the subject panicked\n", case.name.0));
            continue;
        };
        let expected = match case.expect {
            Expect::Value(build) => Ok(build()),
            Expect::Error(build) => Err(build()),
        };
        if expected != answer {
            failed.push(format!(
                "{}: expected {:?}, answered {:?}\n",
                case.name.0, expected, answer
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
