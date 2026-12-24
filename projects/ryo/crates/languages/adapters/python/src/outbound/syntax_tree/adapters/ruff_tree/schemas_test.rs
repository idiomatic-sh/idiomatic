//! Schema unit tests for `ruff_tree`.

use super::schemas;
use super::types::StringContext;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::NodeKind as RuffNode;
use ruff_python_ast::token::TokenKind;
use ryo_language::author::types::ByteSlice;

/// Table row for `map_ruff_node` verification.
struct NodeCase {
    /// Native Ruff node kind.
    input: RuffNode,
    /// Active string context.
    context: StringContext,
    /// Expected Ryo Python kind.
    expected: Kind,
}

const CASES: &[NodeCase] = &[
    NodeCase {
        input: RuffNode::ModModule,
        context: StringContext::Formatted,
        expected: Kind::Node(Node::Module),
    },
    NodeCase {
        input: RuffNode::StmtFunctionDef,
        context: StringContext::Formatted,
        expected: Kind::Node(Node::FunctionDef),
    },
    NodeCase {
        input: RuffNode::InterpolatedElement,
        context: StringContext::Formatted,
        expected: Kind::Node(Node::FormattedValue),
    },
    NodeCase {
        input: RuffNode::InterpolatedElement,
        context: StringContext::Template,
        expected: Kind::Node(Node::Interpolation),
    },
];

#[test]
fn map_ruff_node_and_token_kind_match_python_vocabulary() {
    for case in CASES {
        assert_eq!(
            schemas::map_ruff_node(case.input, case.context),
            case.expected
        );
    }
    assert_eq!(
        schemas::token_kind(TokenKind::Def),
        Kind::Token(Token::Name)
    );
    assert_eq!(
        schemas::token_kind(TokenKind::DoubleStar),
        Kind::Token(Token::Doublestar)
    );
    assert_eq!(
        schemas::token_kind(TokenKind::Comment),
        Kind::Token(Token::Comment)
    );
}

#[test]
fn readable_preserves_byte_length_on_invalid_utf8() {
    let raw = [b'x', b' ', b'=', b' ', 0xFF, b'\n'];
    let text = schemas::readable(ByteSlice::from(raw.as_slice()));
    assert_eq!(text.len(), raw.len());
}
