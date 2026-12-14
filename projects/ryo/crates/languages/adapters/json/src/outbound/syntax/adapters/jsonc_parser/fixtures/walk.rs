//! Independent tree walk over `jsonc_parser`'s AST: names nothing of the adapter, its schemas, or
//! the file tree.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{Leafness, Walked};
use jsonc_parser::ast::Value;
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions, parse_to_ast};
use ryo_language::Offset;

/// Converts a byte index to a `ryo_language::Offset`.
fn offset(index: usize) -> Offset {
    Offset::from(u32::try_from(index).unwrap_or(u32::MAX))
}

/// Converts one `jsonc_parser::ast::Value` into a `Walked` node or token.
fn value_node(value: &Value<'_>) -> Walked {
    match value {
        Value::Object(object) => Walked {
            kind: ryo_language::KindBits::from(Kind::Node(Node::Object)),
            leaf: Leafness::Node,
            start: offset(object.range.start),
            end: offset(object.range.end),
            children: object
                .properties
                .iter()
                .map(|prop| Walked {
                    kind: ryo_language::KindBits::from(Kind::Node(Node::Member)),
                    leaf: Leafness::Node,
                    start: offset(prop.range.start),
                    end: offset(prop.range.end),
                    children: vec![value_node(&prop.value)],
                })
                .collect(),
        },
        Value::Array(array) => Walked {
            kind: ryo_language::KindBits::from(Kind::Node(Node::Array)),
            leaf: Leafness::Node,
            start: offset(array.range.start),
            end: offset(array.range.end),
            children: array.elements.iter().map(value_node).collect(),
        },
        Value::StringLit(lit) => Walked {
            kind: ryo_language::KindBits::from(Kind::Token(Token::String)),
            leaf: Leafness::Token,
            start: offset(lit.range.start),
            end: offset(lit.range.end),
            children: Vec::new(),
        },
        Value::NumberLit(lit) => Walked {
            kind: ryo_language::KindBits::from(Kind::Token(Token::Number)),
            leaf: Leafness::Token,
            start: offset(lit.range.start),
            end: offset(lit.range.end),
            children: Vec::new(),
        },
        Value::BooleanLit(lit) => Walked {
            kind: ryo_language::KindBits::from(Kind::Token(if lit.value {
                Token::True
            } else {
                Token::False
            })),
            leaf: Leafness::Token,
            start: offset(lit.range.start),
            end: offset(lit.range.end),
            children: Vec::new(),
        },
        Value::NullKeyword(lit) => Walked {
            kind: ryo_language::KindBits::from(Kind::Token(Token::Null)),
            leaf: Leafness::Token,
            start: offset(lit.range.start),
            end: offset(lit.range.end),
            children: Vec::new(),
        },
    }
}

/// Parses `text` directly with `jsonc_parser` and returns its independent `Walked` tree.
#[must_use = "returns the independent library tree walk"]
pub(crate) fn walked(text: &str) -> Walked {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::Off,
        tokens: false,
    };
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        ..ParseOptions::default()
    };
    let children = parse_to_ast(text, &collect, &options)
        .ok()
        .and_then(|parsed| parsed.value)
        .map_or_else(Vec::new, |value| vec![value_node(&value)]);
    Walked {
        kind: ryo_language::KindBits::from(Kind::Node(Node::JsonText)),
        leaf: Leafness::Node,
        start: Offset::from(0_u32),
        end: offset(text.len()),
        children,
    }
}
