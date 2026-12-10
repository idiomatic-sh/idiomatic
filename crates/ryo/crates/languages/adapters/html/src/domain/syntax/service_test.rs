//! The `syntax` service's cases.

use super::constants::TARGET_PROPERTY;
use super::service::{
    field_bits, field_name, fields, kind_bits, kind_name, kind_of, kinds, property_id,
};
use super::types::{Kind, Property};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The name of an extra.
    Extra(Extra),
    /// How many extras there are.
    Extras,
    /// The names of the roles, in the order of their numbers, each number its place.
    Fields,
    /// Whether the number a resolved target is kept under is the one after the DOM scalar properties and none of theirs.
    TargetProperty,
}

/// What a row asks.
type Input = Question;
/// The answer, as owned text.
type Value = String;
/// Unused failure type for infallible cases.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("there_is_one_extra"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_roles_are_the_properties_and_the_attribute_numbered_in_order"),
        word: Word::Succeeds,
        input: || Question::Fields,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_resolved_target_is_kept_under_the_number_after_the_dom_properties"),
        word: Word::Succeeds,
        input: || Question::TargetProperty,
        expect: Expect::Value(String::new()),
    },
];

/// Evaluates one `syntax` vocabulary question and verifies its exact result.
fn subject(question: Input) -> Value {
    let (actual, expected) = match question {
        Question::Every => {
            let round = kinds().all(|kind| {
                kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty()
            });
            (format!("{round} {}", kinds().count()), "true 21")
        }
        Question::Extra(extra) => (
            <&str>::from(kind_name(Kind::Extra(extra))).to_owned(),
            "error",
        ),
        Question::Fields => {
            let numbered = fields()
                .enumerate()
                .all(|(place, field)| usize::from(u16::from(field_bits(field))) == place);
            let names = fields()
                .map(|field| <&str>::from(field_name(field)))
                .collect::<Vec<_>>()
                .join("|");
            (
                format!("{numbered} {names}"),
                "true none|attribute|name|namespace|prefix|value|public-id|system-id|document-mode",
            )
        }
        Question::TargetProperty => {
            let dom = [
                Property::Name,
                Property::Namespace,
                Property::Prefix,
                Property::Value,
                Property::PublicId,
                Property::SystemId,
                Property::DocumentMode,
            ]
            .map(|property| u16::from(property_id(property)));
            let target_raw = u16::from(TARGET_PROPERTY);
            let after = dom.iter().max().map(|last| last + 1_u16);
            (
                (after == Some(target_raw) && !dom.contains(&target_raw)).to_string(),
                "true",
            )
        }
        Question::Extras => (
            kinds()
                .filter(|kind| matches!(kind, Kind::Extra(_)))
                .count()
                .to_string(),
            "1",
        ),
    };
    assert_eq!(actual, expected, "unexpected syntax service answer");
    String::new()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
