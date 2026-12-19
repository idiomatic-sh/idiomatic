//! The crate's test support: the rows every `*_test.rs` states its cases in, and the one `run` that checks them.
use std::fmt::Debug;
use std::panic::AssertUnwindSafe;

/// The case word of a row: the four a part's cases are named with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// The operation completes and answers the expected value.
    Succeeds,
    /// The input is refused with the expected error variant.
    Refuses,
    /// A dependency fails and its failure becomes the expected error variant.
    Fails,
    /// A weaker implementation is supplied and the expected error variant rejects it.
    Rejects,
}

/// What a row expects: a value or a full error.
#[derive(Debug)]
pub(crate) enum Expect<V, E> {
    /// The value the subject answers, compared by equality.
    Value(fn() -> V),
    /// The error the subject fails with, compared in full by equality.
    Error(fn() -> E),
}

/// What a case shows, in the product's nouns.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaseName(pub(crate) &'static str);

/// One row of a part's cases.
#[derive(Debug)]
pub(crate) struct Case<I, V, E> {
    /// What the case shows.
    pub(crate) name: CaseName,
    /// The row's one case word.
    pub(crate) word: Word,
    /// Builds the row's input from the fixtures or a constructor.
    pub(crate) input: fn() -> I,
    /// The expected value or error.
    pub(crate) expect: Expect<V, E>,
}

/// Converts a subject's answer into a single `Result<V, E>` for table-driven assertions.
pub(crate) trait CaseOutcome<V, E> {
    /// Extracts the single expected `Result` from this outcome.
    fn into_result(self) -> Result<V, E>;
}

impl<V, E> CaseOutcome<V, E> for Result<V, E> {
    fn into_result(self) -> Result<V, E> {
        self
    }
}

impl<V, E> CaseOutcome<V, E> for Vec<Result<V, E>> {
    fn into_result(mut self) -> Result<V, E> {
        assert_eq!(
            self.len(),
            1_usize,
            "single-request batch case must return exactly one answer"
        );
        self.remove(0_usize)
    }
}

/// Runs every row of `cases` whose word is `word` through `subject` and asserts its expectation.
///
/// A `Succeeds` row expects a `Value` and every other word expects an `Error`; a row that names
/// the other kind is a failure of the table, reported with the row's name. An `Error` is compared by value, in full. A word no row has
/// is a failure too: a runner with nothing to run proves nothing.
///
/// Every row runs: a row that fails (or whose subject panics) does not hide the rows after it, and the one panic names every failed row.
///
/// # Panics
///
/// When a row's expectation is not met, or its kind does not match its word.
pub(crate) fn run<I, V, E, R>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> R)
where
    V: PartialEq + Debug,
    E: PartialEq + Debug,
    R: CaseOutcome<V, E>,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row has the case word {word:?}: a runner with nothing to run proves nothing"
    );
    let mut failed: Vec<String> = Vec::new();
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = match &case.expect {
            Expect::Value(_) => case.word == Word::Succeeds,
            Expect::Error(_) => [Word::Refuses, Word::Fails, Word::Rejects].contains(&case.word),
        };
        if !kind_matches {
            failed.push(format!(
                "{}: a {:?} row expects the wrong kind\n",
                case.name.0, case.word
            ));
            continue;
        }
        let Ok(raw) = std::panic::catch_unwind(AssertUnwindSafe(|| subject((case.input)()))) else {
            failed.push(format!("{}: the subject panicked\n", case.name.0));
            continue;
        };
        let answer = raw.into_result();
        let expected_display;
        let met = match (&case.expect, &answer) {
            (Expect::Value(expected), Ok(actual)) => {
                let want = expected();
                let ok = &want == actual;
                expected_display = format!("{want:?}");
                ok
            }
            (Expect::Error(expected), Err(actual)) => {
                let want = expected();
                let ok = &want == actual;
                expected_display = format!("{want:?}");
                ok
            }
            (Expect::Value(expected), Err(_)) => {
                expected_display = format!("Ok({:?})", expected());
                false
            }
            (Expect::Error(expected), Ok(_)) => {
                expected_display = format!("Err({:?})", expected());
                false
            }
        };
        if !met {
            failed.push(format!(
                "{}: expected {}, answered {:?}\n",
                case.name.0, expected_display, answer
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
