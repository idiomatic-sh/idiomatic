//! The `literal_facts` service's cases: what the literals of a source are and hold.
use super::interface::LiteralFactsServicePort;
use crate::domain::raw_format::types::RawFormatToken;

use super::types::{
    BytesHexOutcome, LiteralPropertiesMatch, RawFormatBodyMatch, StringValue, StringValueMatch,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::TextBuffer;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::types::Numbered;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort as _;
use crate::domain::numeric_literals::types::ParsedNumber;
use crate::fixtures as syntax_files;
use crate::fixtures::contract::QuietKit;
use ryo_language::Flag;

/// A source.
type Input = &'static str;
/// What each literal of the source answers, in order, joined by `|`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_number_is_its_kind_its_value_and_whether_its_digits_are_exact"),
        word: Word::Succeeds,
        input: || "0\n1_000\n0.1\n1e400\n2j\n",
        expect: Expect::Value(
            "integer 0 exact=true|integer 1000 exact=true|float 0.1 exact=true|float inf exact=false|complex zero=false",
        ),
    },
    Case {
        name: CaseName("a_string_holds_its_joined_parts_and_an_interpolating_one_no_value"),
        word: Word::Succeeds,
        input: || "'a' \"b\"\nf'{{c}}'\nf'{d}e'\nb'\\x00\\xff'\n__import__('module')\n",
        expect: Expect::Value(
            "string zero=false|holds \"ab\" loads=false|holds \"{c}\" loads=false|piece \"{c}\"|interpolates|piece \"e\"|bytes zero=false|hex 00ff|string zero=false|holds \"module\" loads=true",
        ),
    },
];

fn subject(literals: &impl LiteralFactsServicePort, source: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let (mut buffer, mut pieces) = (TextBuffer::default(), Vec::new());
        let numbers = crate::domain::numeric_literals::factory::new(
            crate::fixtures::contracts::spelling(),
            crate::fixtures::contracts::nodes(),
            ryo_language::author::concepts::decoded::factory::new(QuietKit),
            QuietKit,
        );
        for Numbered { id, node } in crate::fixtures::contracts::nodes().typed_nodes(file) {
            if let ParsedNumber::Number(found) = numbers.number(file, id, &mut buffer) {
                let exact = found.exact == Flag::Raised;
                shown.push(format!(
                    "{} {} exact={exact}",
                    <&str>::from(found.kind),
                    buffer.0
                ));
            } else if let LiteralPropertiesMatch::Properties(found) = literals.properties(node) {
                let zero = found.zero == Flag::Raised;
                shown.push(format!("{} zero={zero}", <&str>::from(found.kind)));
            } else {
                // A node that is no number and no primitive literal may still be an f-string.
            }
            match literals.string_value(node, &mut buffer) {
                StringValueMatch::Value(StringValue::Known(text)) => {
                    let loads = literals.specifier(file, id) == Flag::Raised;
                    shown.push(format!("holds {:?} loads={loads}", <&str>::from(text)));
                }
                StringValueMatch::Value(StringValue::Interpolated) => {
                    shown.push("interpolates".to_owned());
                }
                StringValueMatch::NotString => {}
            }
            if literals.bytes_hex(node, &mut buffer) == BytesHexOutcome::Written {
                shown.push(format!("hex {}", buffer.0));
            }
            pieces.clear();
            pieces.extend(literals.fragments(node));
            shown.extend(
                pieces
                    .iter()
                    .map(|piece| format!("piece {:?}", <&str>::from(piece.value))),
            );
        }
    });
    Box::leak(shown.join("|").into_boxed_str())
}

fn check(literals: &impl LiteralFactsServicePort) {
    assert_eq!(
        literals.raw_body(RawFormatToken("r'\\n'")),
        RawFormatBodyMatch::Body(crate::domain::raw_format::types::RawFormatBody("\\n"))
    );
    assert_eq!(
        literals.raw_body(RawFormatToken("b'\\n'")),
        RawFormatBodyMatch::NotOrdinaryString
    );
}
#[test]
fn succeeds() {
    let literals = super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::nodes(),
        QuietKit,
    );
    check(&literals);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&literals, input)));
}
