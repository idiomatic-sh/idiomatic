//! Schema unit tests for `ra_tree`.

use super::{KindSchema, RepairedSourceSchema};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::connection::factory as connection_factory;
use crate::domain::connection::interface::ConnectionServicePort as _;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Repaired};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ra_ap_syntax::SyntaxKind;
use ryo_language::Count;
use ryo_language::author::types::ByteSlice;

/// What a schema test row verifies.
#[derive(Clone, Copy)]
enum Scenario {
    /// Map one `ra_ap_syntax::SyntaxKind` through `KindSchema`.
    KindMap(SyntaxKind),
    /// Repair invalid UTF-8 bytes without changing total byte length.
    RepairedLength,
}

/// Expected schema output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Mapped Ryo `Kind`.
    Mapped(Kind),
    /// Preserved byte length after repair.
    Length(usize),
}

type Input = Scenario;
type Value = Outcome;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("maps_source_file_node"),
        word: Word::Succeeds,
        input: || Scenario::KindMap(SyntaxKind::SOURCE_FILE),
        expect: Expect::Value(Outcome::Mapped(Kind::Node(Node::SourceFile))),
    },
    Case {
        name: CaseName("maps_fn_node"),
        word: Word::Succeeds,
        input: || Scenario::KindMap(SyntaxKind::FN),
        expect: Expect::Value(Outcome::Mapped(Kind::Node(Node::Fn))),
    },
    Case {
        name: CaseName("maps_bin_expr_node"),
        word: Word::Succeeds,
        input: || Scenario::KindMap(SyntaxKind::BIN_EXPR),
        expect: Expect::Value(Outcome::Mapped(Kind::Node(Node::BinExpr))),
    },
    Case {
        name: CaseName("maps_plus_token"),
        word: Word::Succeeds,
        input: || Scenario::KindMap(SyntaxKind::PLUS),
        expect: Expect::Value(Outcome::Mapped(Kind::Token(Token::Plus))),
    },
    Case {
        name: CaseName("maps_comment_token"),
        word: Word::Succeeds,
        input: || Scenario::KindMap(SyntaxKind::COMMENT),
        expect: Expect::Value(Outcome::Mapped(Kind::Token(Token::Comment))),
    },
    Case {
        name: CaseName("maps_eof_to_other_extra"),
        word: Word::Succeeds,
        input: || Scenario::KindMap(SyntaxKind::EOF),
        expect: Expect::Value(Outcome::Mapped(Kind::Extra(Extra::Other))),
    },
    Case {
        name: CaseName("repaired_preserves_length_on_invalid_utf8"),
        word: Word::Succeeds,
        input: || Scenario::RepairedLength,
        expect: Expect::Value(Outcome::Length(6)),
    },
];

fn subject(given: Input) -> Value {
    match given {
        Scenario::KindMap(raw) => Outcome::Mapped(Kind::from(KindSchema(raw))),
        Scenario::RepairedLength => {
            let raw = [b'f', b'n', b' ', 0xFF, b'(', b')'];
            let valid = connection_factory::new(QuietKit)
                .validate_source(ByteSlice::from(raw.as_slice()));
            let repaired = Repaired::from(RepairedSourceSchema {
                source: &valid,
                length: Count::from(raw.len()),
            });
            Outcome::Length(repaired.0.len())
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
