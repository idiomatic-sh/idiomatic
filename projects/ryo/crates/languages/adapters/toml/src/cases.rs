//! The crate's test support: the rows every `*_test.rs` states its cases in, and the one `run` that checks them.
use core::panic::AssertUnwindSafe;
use std::fmt::Debug;

/// The case word of a row: the words a part's cases are named with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// The operation completes and answers the expected value.
    Succeeds,
    /// The input is refused with the expected error variant.
    Refuses,
}

/// What a refusal selector answers about an error: whether it is the variant the row names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    /// The error is the variant the row names.
    Matches,
    /// The error is some other variant.
    Differs,
}

/// The result of a `matches!` over an error: whether it is the variant a row picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Matched(pub(crate) bool);

/// Whether an error is the one a row picks, as a selector answers it.
#[must_use = "returns the refusal selection matching the boolean predicate"]
pub(crate) const fn selects(matched: Matched) -> Selection {
    if matched.0 {
        Selection::Matches
    } else {
        Selection::Differs
    }
}

/// What a row expects: a value or an error picked by a selector.
#[derive(Debug)]
pub(crate) enum Expect<V, E> {
    /// The value the subject answers, compared by equality.
    Value(V),
    /// The error the subject fails with, picked by a selector that names its variant.
    Refusal(fn(&E) -> Selection),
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
    /// The expected value or error variant.
    pub(crate) expect: Expect<V, E>,
}

/// Runs every row of `cases` whose word is `word` through `subject` and asserts its expectation.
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
            (Word::Succeeds, Expect::Value(_)) | (Word::Refuses, Expect::Refusal(_))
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
            (Expect::Refusal(selector), Err(actual)) => selector(actual) == Selection::Matches,
            _ => false,
        };
        if !met {
            let expected = match &case.expect {
                Expect::Value(value) => format!("{value:?}"),
                Expect::Refusal(_) => format!("{:?}", case.word),
            };
            failed.push(format!(
                "{}: expected {expected}, answered {answer:?}\n",
                case.name.0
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
