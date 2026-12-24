//! Schema unit tests for `ra_tree`.

use super::schemas;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ra_ap_syntax::SyntaxKind;
use ryo_language::author::types::{ByteSlice, ValidatedSource};

/// Subject entry for `kind_of` table-driven verification.
struct KindCase {
    /// Input `ra_ap_syntax::SyntaxKind`.
    input: SyntaxKind,
    /// Expected mapped Ryo `Kind`.
    expected: Kind,
}

const CASES: &[KindCase] = &[
    KindCase {
        input: SyntaxKind::SOURCE_FILE,
        expected: Kind::Node(Node::SourceFile),
    },
    KindCase {
        input: SyntaxKind::FN,
        expected: Kind::Node(Node::Fn),
    },
    KindCase {
        input: SyntaxKind::BIN_EXPR,
        expected: Kind::Node(Node::BinExpr),
    },
    KindCase {
        input: SyntaxKind::PLUS,
        expected: Kind::Token(Token::Plus),
    },
    KindCase {
        input: SyntaxKind::COMMENT,
        expected: Kind::Token(Token::Comment),
    },
    KindCase {
        input: SyntaxKind::EOF,
        expected: Kind::Extra(Extra::Other),
    },
];

#[test]
fn kind_of_maps_nodes_tokens_and_extras() {
    for case in CASES {
        assert_eq!(schemas::kind_of(case.input), case.expected);
    }
}

#[test]
fn repaired_preserves_length_on_invalid_utf8() {
    let raw = [b'f', b'n', b' ', 0xFF, b'(', b')'];
    let valid = ValidatedSource::from(ByteSlice::from(raw.as_slice()));
    let repaired = schemas::repaired(&valid, raw.len());
    assert_eq!(repaired.0.len(), raw.len());
}
