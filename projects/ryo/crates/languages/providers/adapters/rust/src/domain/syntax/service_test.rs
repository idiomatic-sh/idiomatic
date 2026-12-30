//! Unit tests for Rust syntax kind numbering and published `WalkVocabulary`.
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::KindBits;
use strum::EnumCount as _;

/// What a row asks.
#[derive(Clone, Copy)]
enum Question {
    /// Which kinds of the vocabulary are not the kind their number stands for.
    KindsLostByTheirNumber,
    /// What kind a number nothing stands for is.
    UnknownNumber,
}

/// What an answer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// A count.
    Count(usize),
    /// A decoded kind or the unrecognized kind code.
    Decoded(Result<Kind, KindBits>),
}

type Value = Answer;
type Input = Question;
type Failure = ();

fn subject(question: Input) -> Value {
    match question {
        Question::KindsLostByTheirNumber => Answer::Count(
            types::kinds()
                .filter(|each| types::kind_of(types::kind_bits(*each)) != Ok(*each))
                .count(),
        ),
        Question::UnknownNumber => Answer::Decoded(types::kind_of(KindBits::from(999))),
    }
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_survives_its_number"),
        word: Word::Succeeds,
        input: || Question::KindsLostByTheirNumber,
        expect: Expect::Value(Answer::Count(0)),
    },
    Case {
        name: CaseName("a_number_nothing_stands_for_is_rejected"),
        word: Word::Succeeds,
        input: || Question::UnknownNumber,
        expect: Expect::Value(Answer::Decoded(Err(KindBits(999)))),
    },
];

/// Shared behavioral check for any `SyntaxServicePort`.
fn check(service: &impl SyntaxServicePort) {
    let vocab = service.vocabulary();
    assert_eq!(
        vocab.roots,
        vec!["source-file".into()],
        "Rust root must be source-file"
    );
    assert_eq!(
        usize::from(vocab.node_kinds),
        Node::COUNT,
        "node_kinds must match Node::COUNT"
    );
    assert_eq!(
        vocab.kinds.0.len(),
        Node::COUNT + Token::COUNT + Extra::COUNT,
        "total kinds must equal nodes + tokens + extras"
    );
    assert_eq!(
        vocab.fields.0.len(),
        Field::COUNT,
        "fields must match Field::COUNT"
    );
    assert!(
        !vocab.grammar.is_empty(),
        "static grammar closures must be populated"
    );
    assert!(vocab.fixed.0.is_empty(), "fixed names must be empty");
}

#[test]
fn succeeds() {
    let labels = crate::domain::labels::factory::new(QuietKit);
    let fields = crate::domain::fields::factory::new(QuietKit, labels);
    let syntax = super::factory::new(QuietKit, fields, FieldsServicePort::vocabulary);
    check(&syntax);
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
