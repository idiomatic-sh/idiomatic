//! The `syntax` service's cases.

use super::constants::TARGET_PROPERTY;
use super::service::{kind_bits, kind_name, kind_of, kinds};
use super::types::{Kind, Property};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::interface::FieldCodes as _;
use crate::domain::syntax::interface::{Properties as _, Syntax as _};
use crate::domain::syntax::types::Field;
use strum::IntoEnumIterator as _;

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// Namespace-sensitive link classification.
    UrlAttributes,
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
        name: CaseName("url_attributes_follow_namespace_rules"),
        word: Word::Succeeds,
        input: || Question::UrlAttributes,
        expect: Expect::Value(String::new()),
    },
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
        Question::UrlAttributes => {
            check_url_attributes();
            return String::new();
        }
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
            let grammar = crate::domain::syntax::service::SyntaxService::new(
                crate::fixtures::contract::QuietKit,
            );
            let numbered = Field::iter()
                .enumerate()
                .all(|(place, field)| usize::from(u16::from(grammar.field_bits(field))) == place);
            let names = Field::iter()
                .map(|field| <&str>::from(grammar.field_name(field)))
                .collect::<Vec<_>>()
                .join("|");
            (
                format!("{numbered} {names}"),
                "true none|attribute|name|namespace|prefix|value|public-id|system-id|document-mode",
            )
        }
        Question::TargetProperty => {
            let grammar = super::service::SyntaxService::new(crate::fixtures::contract::QuietKit);
            let dom = [
                Property::Name,
                Property::Namespace,
                Property::Prefix,
                Property::Value,
                Property::PublicId,
                Property::SystemId,
                Property::DocumentMode,
            ]
            .map(|property| u16::from(grammar.property_id(property)));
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

/// Check the same attribute in both HTML and SVG namespaces.
fn check_url_attributes() {
    use super::interface::Attributes as _;
    use super::types::Reference;
    let reader = super::service::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let html = "http://www.w3.org/1999/xhtml";
    let svg = "http://www.w3.org/2000/svg";
    let xlink = "http://www.w3.org/1999/xlink";
    for (element, attribute, expected) in [
        ([html, "a"], ["", "href"], Reference::Url),
        ([html, "a"], [xlink, "href"], Reference::Other),
        ([html, "span"], ["", "href"], Reference::Other),
        ([svg, "use"], [xlink, "href"], Reference::Url),
        ([svg, "use"], ["", "href"], Reference::Url),
        ([svg, "use"], [html, "href"], Reference::Other),
    ] {
        assert_eq!(
            reader.url_valued(
                element.map(ryo_language::NameText::from),
                attribute.map(ryo_language::NameText::from)
            ),
            expected
        );
    }
}
