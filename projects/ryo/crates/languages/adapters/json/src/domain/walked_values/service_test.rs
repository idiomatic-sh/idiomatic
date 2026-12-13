//! Cases for `WalkedValuesService`: float formatting, integer/radix classification, and comment stripping.

use super::interface::WalkedValues as _;
use super::service::WalkedValuesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{Decodings, JsonSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FileId, FrozenDictionary, Lookup as _, Offset, Position, TextId,
    TreeWrite as _, finished, share, writer,
};
use std::borrow::Cow;

/// Input syntax kind and source text.
type Input = (Kind, &'static str);
/// Extracted number or stripped comment.
type Value = Cow<'static, str>;
/// Value inspection never fails.
type Failure = ();

/// Test cases for `WalkedValuesService`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("largest_integer_within_range_is_retained"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "9223372036854775807"),
        expect: Expect::Value(Cow::Borrowed("9223372036854775807")),
    },
    Case {
        name: CaseName("integer_overflow_keeps_the_empty_numeric_column"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "9223372036854775808"),
        expect: Expect::Value(Cow::Borrowed("0")),
    },
    Case {
        name: CaseName("empty_comment_has_an_empty_spelling"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::LineComment), "//"),
        expect: Expect::Value(Cow::Borrowed("")),
    },
    Case {
        name: CaseName("formats_exponent_float_as_decimal"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "1e3"),
        expect: Expect::Value(Cow::Borrowed("1000.0")),
    },
    Case {
        name: CaseName("formats_fractional_float_in_shortest_form"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "0.5"),
        expect: Expect::Value(Cow::Borrowed("0.5")),
    },
    Case {
        name: CaseName("strips_line_comment_delimiter"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::LineComment), "// hello"),
        expect: Expect::Value(Cow::Borrowed(" hello")),
    },
    Case {
        name: CaseName("strips_block_comment_delimiters"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::BlockComment), "/* mid */"),
        expect: Expect::Value(Cow::Borrowed(" mid ")),
    },
];

/// Builds a single-token tree, extracts its float or comment text, and compares it against expected text.
fn subject((token_kind, raw): Input) -> Value {
    let kit = crate::fixtures::contract::QuietKit;
    let view =
        crate::domain::file_view::service::FileViewService::new(ryo_language::CellsService, kit);
    let grammar = crate::SyntaxService::new(kit);
    let values = WalkedValuesService::new(view, ryo_language::DecodedService, kit, grammar.clone());
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let mut sink = writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        kind_bits(Kind::Node(Node::JsonText)),
        grammar.field_bits(Field::None),
        Offset::from(0_u32),
    );
    sink.token(
        kind_bits(token_kind),
        grammar.field_bits(
            if grammar.is_value(token_kind) == crate::domain::syntax::types::Valueness::Value {
                Field::Value
            } else {
                Field::None
            },
        ),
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
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let pos = Position::from(1_u32);
    if values.value_kind(&syntax, pos) == Some(ryo_language::ValueKind::Integer) {
        return Cow::Owned(i64::from(values.integer(&syntax, pos)).to_string());
    }
    let sym = match token_kind {
        Kind::Token(Token::Number) => values.float(&syntax, &mut words, pos),
        Kind::Extra(Extra::LineComment | Extra::BlockComment) => {
            values.comment_text(&syntax, &mut words, pos)
        }
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(Extra::Error) => {
            return Cow::Borrowed("unexpected");
        }
    };
    let lookup = share(&words);
    let bytes = <&[u8]>::from(lookup.text(TextId::from(u32::from(sym))));
    let text = std::str::from_utf8(bytes).expect("a valid output word");
    Cow::Owned(text.to_owned())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
