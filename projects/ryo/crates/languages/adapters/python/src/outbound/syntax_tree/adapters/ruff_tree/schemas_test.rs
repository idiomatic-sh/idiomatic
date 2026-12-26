//! Schema unit tests for `ruff_tree`.

use super::{ParseInputSchema, RuffNodeSchema, RuffTokenSchema};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::adapters::ruff_tree::types::StringContext;
use crate::settings::Settings;
use ruff_python_ast::NodeKind as RuffNode;
use ruff_python_ast::token::TokenKind;
use ruff_python_parser::ParseOptions;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;

/// What a schema case row tests.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Map a Ruff node kind with string interpolation context.
    Node(RuffNode, StringContext),
    /// Map a Ruff token kind.
    Token(TokenKind),
    /// Repair invalid UTF-8 bytes preserving byte length.
    InvalidUtf8Length,
    /// Convert file name and settings into `ParseOptions`.
    StubOptions,
}

/// Expected outcome of a schema conversion row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    /// Mapped Python vocabulary `Kind`.
    Kind(Kind),
    /// Preserved byte length of repaired source.
    ByteLen(usize),
    /// Parse options successfully constructed.
    OptionsReady,
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("module_node_maps_to_python_module"),
        word: Word::Succeeds,
        input: || Given::Node(RuffNode::ModModule, StringContext::Formatted),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::Module))),
    },
    Case {
        name: CaseName("function_def_node_maps_to_python_function_def"),
        word: Word::Succeeds,
        input: || Given::Node(RuffNode::StmtFunctionDef, StringContext::Formatted),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::FunctionDef))),
    },
    Case {
        name: CaseName("formatted_interpolated_element_maps_to_formatted_value"),
        word: Word::Succeeds,
        input: || Given::Node(RuffNode::InterpolatedElement, StringContext::Formatted),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::FormattedValue))),
    },
    Case {
        name: CaseName("template_interpolated_element_maps_to_interpolation"),
        word: Word::Succeeds,
        input: || Given::Node(RuffNode::InterpolatedElement, StringContext::Template),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::Interpolation))),
    },
    Case {
        name: CaseName("def_keyword_token_maps_to_name"),
        word: Word::Succeeds,
        input: || Given::Token(TokenKind::Def),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Name))),
    },
    Case {
        name: CaseName("double_star_token_maps_to_doublestar"),
        word: Word::Succeeds,
        input: || Given::Token(TokenKind::DoubleStar),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Doublestar))),
    },
    Case {
        name: CaseName("comment_token_maps_to_comment"),
        word: Word::Succeeds,
        input: || Given::Token(TokenKind::Comment),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Comment))),
    },
    Case {
        name: CaseName("readable_preserves_byte_length_on_invalid_utf8"),
        word: Word::Succeeds,
        input: || Given::InvalidUtf8Length,
        expect: Expect::Value(Seen::ByteLen(6)),
    },
    Case {
        name: CaseName("parse_input_schema_builds_stub_options"),
        word: Word::Succeeds,
        input: || Given::StubOptions,
        expect: Expect::Value(Seen::OptionsReady),
    },
];

/// Runs one schema conversion row.
fn subject(given: Input) -> Value {
    match given {
        Given::Node(kind, strings) => Seen::Kind(Kind::from(RuffNodeSchema { kind, strings })),
        Given::Token(kind) => Seen::Kind(Kind::from(RuffTokenSchema(kind))),
        Given::InvalidUtf8Length => {
            let raw = [b'x', b' ', b'=', b' ', 0xFF, b'\n'];
            let text = super::readable(ByteSlice::from(raw.as_slice()));
            Seen::ByteLen(text.len())
        }
        Given::StubOptions => {
            let options = ParseOptions::from(ParseInputSchema {
                file: NameText::from("stub.pyi"),
                settings: Settings::default(),
            });
            let parsed = ruff_python_parser::parse_unchecked("x: int\n", options);
            assert_eq!(parsed.errors(), []);
            Seen::OptionsReady
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
