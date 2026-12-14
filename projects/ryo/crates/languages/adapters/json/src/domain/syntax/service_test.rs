//! The `syntax` service's cases.

use super::types::Kind;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use strum::IntoEnumIterator as _;

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The name of an extra.
    Extra(Extra),
    /// How many extras there are.
    Extras,
    /// The names of the roles, in the order of their numbers, each with its number.
    Roles,
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = &'static str;
/// Syntax vocabulary checks never fail.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value("true 19"),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value("error"),
    },
    Case {
        name: CaseName("there_are_three_extras"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value("3"),
    },
    Case {
        name: CaseName("every_role_is_named_by_its_number"),
        word: Word::Succeeds,
        input: || Question::Roles,
        expect: Expect::Value("0:none 1:name 2:value"),
    },
];

/// Answers one syntax vocabulary question.
fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Every => {
            let round = crate::fixtures::kinds::all().all(|kind| {
                Kind::from(ryo_language::KindBits::from(kind)) == kind
                    && !<&str>::from(ryo_language::NameText::from(kind)).is_empty()
            });
            format!("{round} {}", crate::fixtures::kinds::all().count())
        }
        Question::Extra(extra) => {
            <&str>::from(ryo_language::NameText::from(Kind::Extra(extra))).to_owned()
        }
        Question::Extras => crate::fixtures::kinds::all()
            .filter(|kind| matches!(kind, Kind::Extra(_)))
            .count()
            .to_string(),
        Question::Roles => crate::domain::syntax::types::Field::iter()
            .map(|field| {
                format!(
                    "{}:{}",
                    u16::from(ryo_language::FieldCode::from(field)),
                    <&str>::from(ryo_language::NameText::from(field))
                )
            })
            .collect::<Vec<_>>()
            .join(" "),
    };
    match answer.as_str() {
        "true 19" => "true 19",
        "error" => "error",
        "3" => "3",
        "0:none 1:name 2:value" => "0:none 1:name 2:value",
        _ => "unexpected",
    }
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl super::SyntaxServicePort) {
    let expected = include_str!("../../../tests/fixtures/vocabulary/expected.txt")
        .lines()
        .map(ryo_language::NameText::from)
        .collect::<Vec<_>>();
    let names = service.vocabulary();
    assert_eq!(names.kinds.0, expected);
    assert_eq!(
        names.fields.0,
        ["none", "name", "value"].map(ryo_language::NameText::from)
    );
    assert_eq!(names.fixed.0, Vec::<ryo_language::NameText<'_>>::new());
}

#[test]
fn succeeds() {
    check(&super::factory::new(crate::fixtures::contract::QuietKit));
    let point = ryo_replay::PointProbe::new("ryo_json::domain::syntax::service::kind_names");
    point
        .verify_once(|| check(&super::factory::new(point.worker())))
        .expect("one vocabulary build");
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
