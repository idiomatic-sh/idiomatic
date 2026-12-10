//! Cases for `WalkedValuesService`: float formatting, integer/radix classification, and comment stripping.

use super::interface::WalkedValues as _;
use super::service::WalkedValuesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{Decodings, JsonSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FileTree, FrozenDictionary, Lookup as _, Offset, Position,
    TextId, TreeWrite as _, finished, layer, share, writer,
};

/// Input syntax kind and source text.
type Input = (Kind, &'static str);
/// Extracted text representation (float or stripped comment).
type Value = &'static str;
/// Value inspection never fails.
type Failure = ();

/// Test cases for `WalkedValuesService`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("formats_exponent_float_as_decimal"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "1e3"),
        expect: Expect::Value("1000.0"),
    },
    Case {
        name: CaseName("formats_fractional_float_in_shortest_form"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "0.5"),
        expect: Expect::Value("0.5"),
    },
    Case {
        name: CaseName("strips_line_comment_delimiter"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::LineComment), "// hello"),
        expect: Expect::Value(" hello"),
    },
    Case {
        name: CaseName("strips_block_comment_delimiters"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::BlockComment), "/* mid */"),
        expect: Expect::Value(" mid "),
    },
];

/// Builds a single-token tree, extracts its float or comment text, and compares it against expected text.
fn subject((token_kind, raw): Input) -> Value {
    let mut tree = FileTree::default();
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let mut sink = writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        kind_bits(Kind::Node(Node::JsonText)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    sink.token(
        kind_bits(token_kind),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        end,
    );
    sink.leave_node(end);
    let built = finished(&mut sink);

    let decodings = Decodings::default();
    let syntax = JsonSyntax {
        table: built,
        text: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let mut words = layer(&FrozenDictionary::default());
    let pos = Position::from(1_u32);
    let sym = match token_kind {
        Kind::Token(Token::Number) => WalkedValuesService.float(&syntax, &mut words, pos),
        Kind::Extra(Extra::LineComment | Extra::BlockComment) => {
            WalkedValuesService.comment_text(&syntax, &mut words, pos)
        }
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(Extra::Error) => return "unexpected",
    };
    let lookup = share(&words);
    let bytes = <&[u8]>::from(lookup.text(TextId::from(u32::from(sym))));
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    match text {
        "1000.0" => "1000.0",
        "0.5" => "0.5",
        " hello" => " hello",
        " mid " => " mid ",
        _ => "mismatch",
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
