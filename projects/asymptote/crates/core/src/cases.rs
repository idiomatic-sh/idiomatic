//! The crate's test support: the rows every `*_test.rs` states its cases in, and the one `run` that checks them.

use std::fmt::Debug;

/// The case word of a row: the four a part's cases are named with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// The operation completes and answers the expected value.
    Succeeds,
    /// The input is refused with the expected error variant.
    Refuses,
    /// A dependency fails and its failure becomes the expected error variant.
    Fails,
    /// A weaker implementation is supplied and the expected error variant rejects it.
    Rejects,
}

/// What a refusal selector answers about an error: whether it is the variant the row names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// The error is the variant the row names.
    Matches,
    /// The error is some other variant.
    Differs,
}

/// What a row expects: a value, an error variant, or an error picked by a selector.
#[derive(Debug)]
pub enum Expect<V, E> {
    /// The value the subject answers, compared by equality.
    Value(V),
    /// The error variant the subject fails with, compared in full by equality.
    Error {
        /// The exact expected error value.
        expected: E,
        /// Equality captured at construction; opaque errors use a contextual selector instead.
        compare: fn(&E, &E) -> Selection,
    },
    /// The error the subject fails with, picked by a selector that names its variant, for an error
    /// that cannot be written in a constant (it holds an allocation); a non-capturing closure
    /// coerces to the `fn` pointer in a `const`.
    Refusal(fn(&E) -> Selection),
}

impl<V, E: PartialEq> Expect<V, E> {
    /// Expect the complete error value, without imposing equality on selector-only cases.
    #[must_use]
    pub const fn error(expected: E) -> Self {
        Self::Error {
            expected,
            compare: Self::compare,
        }
    }

    /// The comparison an exact error expectation carries: the whole error, by equality.
    fn compare(expected: &E, actual: &E) -> Selection {
        if expected == actual {
            Selection::Matches
        } else {
            Selection::Differs
        }
    }
}

/// What a case shows, in the product's nouns.
#[derive(Clone, Copy, Debug)]
pub struct CaseName(pub &'static str);

/// One row of a part's cases.
#[derive(Debug)]
pub struct Case<I, V, E> {
    /// What the case shows.
    pub name: CaseName,
    /// The row's one case word.
    pub word: Word,
    /// Builds the row's input from the fixtures or a constructor.
    pub input: fn() -> I,
    /// The expected value or error variant.
    pub expect: Expect<V, E>,
}

/// Runs every row of `cases` whose word is `word` through `subject` and asserts its expectation.
///
/// A `Succeeds` row expects a `Value` and every other word expects an `Error` or a `Refusal`; a row that names
/// the other kind is a failure of the table, reported with the row's name.
///
/// # Panics
///
/// When a row's expectation is not met, or its kind does not match its word.
pub fn run<I, V, E>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> Result<V, E>)
where
    V: PartialEq + Debug,
    E: Debug,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row has the case word {word:?}: a runner with nothing to run proves nothing"
    );
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = matches!(
            (case.word, &case.expect),
            (Word::Succeeds, Expect::Value(_))
                | (
                    Word::Refuses | Word::Fails | Word::Rejects,
                    Expect::Error { .. } | Expect::Refusal(_)
                )
        );
        assert!(
            kind_matches,
            "{}: a {:?} row expects the wrong kind",
            case.name.0, case.word
        );
        let answer = subject((case.input)());
        let met = match (&case.expect, &answer) {
            (Expect::Value(expected), Ok(actual)) => expected == actual,
            (Expect::Refusal(selects), Err(actual)) => selects(actual) == Selection::Matches,
            (Expect::Error { expected, compare }, Err(actual)) => {
                compare(expected, actual) == Selection::Matches
            }
            _ => false,
        };
        // The expectation is shown by its value, never by the selector or comparator it carries: a function
        // pointer prints only its address, so a refusal is shown by its row's case word.
        let expected: &dyn Debug = match &case.expect {
            Expect::Value(value) => value,
            Expect::Error { expected, .. } => expected,
            Expect::Refusal(_) => &case.word,
        };
        assert!(
            met,
            "{}: expected {expected:?}, answered {answer:?}",
            case.name.0
        );
    }
}

/// `SplitMix64` with a local state so replay needs only the failing seed.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct Seed(pub u64);

#[cfg(test)]
impl Seed {
    /// Draw the high half of the next mixed word.
    pub(crate) fn draw(&mut self) -> Draw {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let [_, _, _, _, first, second, third, fourth] = (word ^ (word >> 31)).to_le_bytes();
        Draw(u32::from_le_bytes([first, second, third, fourth]))
    }
}

/// A generated sample independent of the machine word size.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draw(pub u32);
