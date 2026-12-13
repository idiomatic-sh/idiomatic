//! The `syntax` service's cases.

use super::interface::SyntaxFlags as _;
use super::service::{kind_bits, kind_name, kind_of, kinds};
use super::types::Kind;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::relations::interface::ReadNumbers as _;
use crate::domain::relations::interface::ReadSyntaxFlags as _;
use crate::domain::syntax_reading::interface::WriteNumbers as _;
use ryo_language::{Flag, NameText};

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The name of an extra.
    Extra(Extra),
    /// How many extras there are.
    Extras,
    /// Whether doc-comment and numeric-exactness helpers behave as expected.
    Helpers,
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value("true 203"),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value("error"),
    },
    Case {
        name: CaseName("extras_preserve_gaps_hashbangs_and_invalid_input"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value("3"),
    },
    Case {
        name: CaseName("doc_comments_and_exact_numeric_digits_are_classified"),
        word: Word::Succeeds,
        input: || Question::Helpers,
        expect: Expect::Value("true"),
    },
];

fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Every => {
            let round = kinds().all(|kind| {
                kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty()
            });
            format!("{round} {}", kinds().count())
        }
        Question::Extra(extra) => <&str>::from(kind_name(Kind::Extra(extra))).to_owned(),
        Question::Extras => kinds()
            .filter(|kind| matches!(kind, Kind::Extra(_)))
            .count()
            .to_string(),
        Question::Helpers => {
            let readers = crate::fixtures::quiet_readers();
            let flags = readers.flags();
            let doc = flags.documentation_of(NameText::from("/** docs */")) == Flag::Raised
                && flags.documentation_of(NameText::from("/**/")) == Flag::Lowered;
            let exact = readers.numbers().exactness_of(
                NameText::from("float"),
                NameText::from("1"),
                NameText::from("1"),
            ) == Flag::Raised;
            (doc && exact).to_string()
        }
    };
    Box::leak(answer.into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
