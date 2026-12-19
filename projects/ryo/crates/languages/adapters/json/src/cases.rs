//! The crate's test support: the rows every `*_test.rs` states its cases in, and the one `run` that checks them.
use core::panic::AssertUnwindSafe;
use std::fmt::Debug;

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
    Value(V),
    /// The error the subject fails with, compared in full by equality.
    Error(E),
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
pub(crate) fn run<I, V, E>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> Result<V, E>)
where
    V: PartialEq + Debug,
    E: PartialEq + Debug,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row has the case word {word:?}: a runner with nothing to run proves nothing"
    );
    let mut failed: Vec<String> = Vec::new();
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = matches!(
            (case.word, &case.expect),
            (Word::Succeeds, Expect::Value(_))
                | (
                    Word::Refuses | Word::Fails | Word::Rejects,
                    Expect::Error(_)
                )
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

#[test]
fn exercises_every_case_word() {
    const TABLE: &[Case<u8, u8, u8>] = &[
        Case {
            name: CaseName("succeeds"),
            word: Word::Succeeds,
            input: || 1,
            expect: Expect::Value(1),
        },
        Case {
            name: CaseName("refuses"),
            word: Word::Refuses,
            input: || 2,
            expect: Expect::Error(2),
        },
        Case {
            name: CaseName("fails"),
            word: Word::Fails,
            input: || 3,
            expect: Expect::Error(3),
        },
        Case {
            name: CaseName("rejects"),
            word: Word::Rejects,
            input: || 4,
            expect: Expect::Error(4),
        },
    ];
    run(TABLE, Word::Succeeds, Ok);
    run(TABLE, Word::Refuses, Err);
    run(TABLE, Word::Fails, Err);
    run(TABLE, Word::Rejects, Err);
}
