//! Fixed grammar numbering, unknown codes and vocabulary coverage.
use super::service::{kind_bits, kind_of, kinds};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::Sample;
use crate::fixtures::kinds::sample;
use ryo_language::KindBits;

#[derive(Clone, Copy)]
enum Question {
    /// Which kinds of the vocabulary are not the kind their number stands for.
    KindsLostByTheirNumber,
    /// What kind a number nothing stands for is.
    UnknownNumber,
    /// How many kinds are marked unread with no reason.
    UnreadWithoutReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// A count.
    Count(usize),
    /// A kind.
    Kind(Kind),
}
type Value = Answer;
type Input = Question;
type Failure = ();

fn subject(question: Input) -> Value {
    match question {
        Question::KindsLostByTheirNumber => Answer::Count(
            kinds()
                .filter(|each| kind_of(kind_bits(*each)) != *each)
                .count(),
        ),
        Question::UnknownNumber => Answer::Kind(kind_of(KindBits::from(999))),
        Question::UnreadWithoutReason => Answer::Count(
            kinds()
                .filter(|each| matches!(sample(*each), Sample::Unread(why) if why.is_empty()))
                .count(),
        ),
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_survives_its_number"),
        word: Word::Succeeds,
        input: || Question::KindsLostByTheirNumber,
        expect: Expect::Value(Answer::Count(0)),
    },
    Case {
        name: CaseName("a_number_nothing_stands_for_is_other"),
        word: Word::Succeeds,
        input: || Question::UnknownNumber,
        expect: Expect::Value(Answer::Kind(Kind::Extra(Extra::Other))),
    },
    Case {
        name: CaseName("no_kind_is_marked_unread_without_a_reason"),
        word: Word::Succeeds,
        input: || Question::UnreadWithoutReason,
        expect: Expect::Value(Answer::Count(0)),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |question| Ok(subject(question)));
}
