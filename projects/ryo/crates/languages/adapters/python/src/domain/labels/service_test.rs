//! The `labels` service's cases: the number and the name the element table holds for a role, and the whole vocabulary.
use super::interface::LabelsServicePort;
use super::types::Field;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use strum::IntoEnumIterator as _;

/// What a row asks of the vocabulary.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// One role: its number and its name.
    Role(Field),
    /// Every role: how many there are, and the name of the last.
    Vocabulary,
}
/// What a row is given.
type Input = Given;
/// A number and a name: a role's own, or the vocabulary's size and its last role's name.
type Value = (u16, &'static str);
/// Naming a role is never refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_edge_with_no_field_is_role_zero"),
        word: Word::Succeeds,
        input: || Given::Role(Field::None),
        expect: Expect::Value((0, "none")),
    },
    Case {
        name: CaseName("body_has_its_number_and_kebab_name"),
        word: Word::Succeeds,
        input: || Given::Role(Field::Body),
        expect: Expect::Value((1, "body")),
    },
    Case {
        name: CaseName("the_vocabulary_lists_every_role_in_number_order"),
        word: Word::Succeeds,
        input: || Given::Vocabulary,
        expect: Expect::Value((70, "asname")),
    },
];

/// Reads the role or the vocabulary the row names.
fn subject(given: Input) -> (u16, &'static str) {
    match given {
        Given::Role(field) => (
            u16::from(FieldCode::from(field)),
            <&str>::from(NameText::from(field)),
        ),
        Given::Vocabulary => {
            let names = super::factory::new(QuietKit).names();
            let count = u16::try_from(names.0.len()).unwrap_or(u16::MAX);
            let numbered = names.0.len() == Field::iter().count()
                && Field::iter().enumerate().all(|(at, field)| {
                    usize::from(u16::from(FieldCode::from(field))) == at
                        && names.0.get(at) == Some(&NameText::from(field))
                });
            let last = names.0.last().map_or("", |name| <&str>::from(*name));
            (if numbered { count } else { 0 }, last)
        }
    }
}

/// Every published field must agree with the language fixture.
fn check(service: &impl LabelsServicePort) {
    let expected = FieldNames(
        include_str!("../../../tests/fixtures/field_names/expected.txt")
            .lines()
            .map(NameText::from)
            .collect(),
    );
    assert_eq!(service.names(), expected);
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
