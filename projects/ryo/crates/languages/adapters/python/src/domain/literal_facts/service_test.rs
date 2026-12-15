//! The `literal_facts` service's cases: what the literals of a source are and hold.
use super::interface::{LiteralFacts as _, WriteLiteralFacts as _};
use super::service::{LiteralFactsService, LiteralWriter};
use super::types::StringValue;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::TextBuffer;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::Numbered;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::syntax_files;
use ryo_language::{Flag, ProjectInputsServicePort as _};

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

fn subject(source: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let (mut buffer, mut pieces) = (TextBuffer::default(), Vec::new());
        let numbers = crate::domain::numeric_literals::factory::new(
            crate::fixtures::contracts::spelling(),
            NodeService,
            ryo_language::factory::new(QuietKit).decoded(),
            QuietKit,
        );
        let literals = LiteralWriter::new(
            crate::fixtures::contracts::spelling(),
            NodeService,
            QuietKit,
        );
        for Numbered { id, node } in NodeService.typed_nodes(file) {
            if let Some(found) = numbers.number(file, id, &mut buffer) {
                let exact = found.exact == Flag::Raised;
                shown.push(format!(
                    "{} {} exact={exact}",
                    <&str>::from(found.kind),
                    buffer.0
                ));
            } else if let Some(found) = LiteralFactsService.properties(node) {
                let zero = found.zero == Flag::Raised;
                shown.push(format!("{} zero={zero}", <&str>::from(found.kind)));
            } else {
                // A node that is no number and no primitive literal may still be an f-string.
            }
            match LiteralFactsService.string_value(node, &mut buffer) {
                Some(StringValue::Known(text)) => {
                    let loads = literals.specifier(file, id) == Flag::Raised;
                    shown.push(format!("holds {:?} loads={loads}", <&str>::from(text)));
                }
                Some(StringValue::Interpolated) => shown.push("interpolates".to_owned()),
                None => {}
            }
            if LiteralFactsService.bytes_hex(node, &mut buffer).is_some() {
                shown.push(format!("hex {}", buffer.0));
            }
            pieces.clear();
            literals.fragments(node, |piece| pieces.push(piece));
            shown.extend(
                pieces
                    .iter()
                    .map(|piece| format!("piece {:?}", <&str>::from(piece.value))),
            );
        }
    });
    Box::leak(shown.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
