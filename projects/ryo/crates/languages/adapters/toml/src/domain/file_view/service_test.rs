//! Unit cases for `FileViewService`.

use super::interface::FileView as _;
use super::types::{DecodedSlice, Decodings, TomlSyntax, WrittenSlice};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::view;
use ryo_language::{
    ByteSlice, Count, FileId, FrozenDictionary, NameText, Offset, Position, TreeWrite as _,
};

/// Scenarios exercising `FileViewService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Decoded token text recorded at a span is returned by `decoded`.
    RecordAndDecode,
    /// Interning the same string twice returns the same symbol.
    WordInterning,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = bool;
/// Infallible unit test.
type Failure = ();

/// Table of `file_view` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("record_and_decode_round_trips_token_text"),
        word: Word::Succeeds,
        input: || Scenario::RecordAndDecode,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("word_interns_equal_strings_to_same_symbol"),
        word: Word::Succeeds,
        input: || Scenario::WordInterning,
        expect: Expect::Value(true),
    },
];

/// Runs one `file_view` scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RecordAndDecode => {
            let mut file_tree = ryo_language::FileTrees::empty(
                &ryo_language::FileTreeFactory::new(crate::fixtures::contract::QuietKit),
            );
            let mut writer = ryo_language::writer(&mut file_tree, Count::from(32_usize));
            writer.enter_node(
                kind_bits(Kind::Node(Node::Toml)),
                crate::fixtures::contracts::grammar().field_bits(Field::None),
                Offset::from(0_u32),
            );
            writer.token(
                kind_bits(Kind::Token(Token::BasicString)),
                crate::fixtures::contracts::grammar().field_bits(Field::None),
                Offset::from(0_u32),
                Offset::from(6_u32),
            );
            writer.leave_node(Offset::from(6_u32));
            let table = ryo_language::finished(&mut writer);
            let mut decodings = Decodings::default();
            view().record(
                &mut decodings,
                Offset::from(0_u32),
                Offset::from(6_u32),
                DecodedSlice("a\nb"),
            );
            let syntax = TomlSyntax {
                table,
                text: ByteSlice::from(b"\"a\\nb\"".as_slice()),
                file: FileId::from(0_u32),
                decodings: &decodings,
            };
            let pos = Position::from(1_u32);
            view().decoded(&syntax, pos) == Some(DecodedSlice("a\nb"))
                && view().written(&syntax, pos) == WrittenSlice("\"a\\nb\"")
                && view().kind(&syntax, pos) == Kind::Token(Token::BasicString)
        }
        Scenario::WordInterning => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let first = view().word(&mut words, NameText::from("package"));
            let second = view().word(&mut words, NameText::from("package"));
            let other = view().word(&mut words, NameText::from("version"));
            first == second && first != other
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
