//! The library's own tree of a file, in the language's kinds: parses HTML directly with
//! `swc_html_parser` without touching the production adapter, its schemas, or the file tree.
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::{Leafness, Walked};
use ryo_language::Offset;
use swc_common::input::StringInput;
use swc_common::{BytePos, Span};
use swc_html_ast::{Child, Element};
use swc_html_parser::lexer::Lexer;
use swc_html_parser::parser::{Parser, ParserConfig};

/// Converts an SWC 1-based `Span` into `(start, end)` `Offset`s.
fn span_bounds(span: Span) -> (Offset, Offset) {
    if span.is_dummy() {
        (Offset::from(0_u32), Offset::from(0_u32))
    } else {
        (
            Offset::from(span.lo.0.saturating_sub(1_u32)),
            Offset::from(span.hi.0.saturating_sub(1_u32)),
        )
    }
}

/// Converts an SWC `Element` into a `Walked` subtree.
fn walk_element(elem: &Element) -> Walked {
    let (start, end) = span_bounds(elem.span);
    let mut children: Vec<Walked> = elem.children.iter().map(walk_child).collect();
    if let Some(fragment) = &elem.content {
        let (frag_start, frag_end) = span_bounds(fragment.span);
        children.push(Walked {
            kind: syntax_types::kind_bits(Kind::Node(Node::DocumentFragment)),
            leaf: Leafness::Node,
            start: frag_start,
            end: frag_end,
            children: fragment.children.iter().map(walk_child).collect(),
        });
    }
    Walked {
        kind: syntax_types::kind_bits(Kind::Node(Node::Element)),
        leaf: Leafness::Node,
        start,
        end,
        children,
    }
}

/// Converts an SWC DOM `Child` into a `Walked` subtree.
fn walk_child(item: &Child) -> Walked {
    match item {
        Child::Element(elem) => walk_element(elem),
        Child::DocumentType(doctype) => {
            let (start, end) = span_bounds(doctype.span);
            Walked {
                kind: syntax_types::kind_bits(Kind::Node(Node::DocumentType)),
                leaf: Leafness::Node,
                start,
                end,
                children: Vec::new(),
            }
        }
        Child::Text(text) => {
            let (start, end) = span_bounds(text.span);
            Walked {
                kind: syntax_types::kind_bits(Kind::Node(Node::Text)),
                leaf: Leafness::Token,
                start,
                end,
                children: Vec::new(),
            }
        }
        Child::Comment(comment) => {
            let (start, end) = span_bounds(comment.span);
            Walked {
                kind: syntax_types::kind_bits(Kind::Node(Node::Comment)),
                leaf: Leafness::Token,
                start,
                end,
                children: Vec::new(),
            }
        }
    }
}

/// Parses `text` with `swc_html_parser` directly and gathers its native DOM tree.
#[must_use = "returns the independent SWC HTML DOM walk"]
pub(crate) fn walked(text: &str) -> Walked {
    let end = u32::try_from(text.len()).unwrap_or(u32::MAX);
    let lexer = Lexer::new(StringInput::new(
        text,
        BytePos(1),
        BytePos(end.saturating_add(1_u32)),
    ));
    let mut parser = Parser::new(
        lexer,
        ParserConfig {
            scripting_enabled: true,
            ..ParserConfig::default()
        },
    );
    let children = parser.parse_document().map_or_else(
        |_| Vec::new(),
        |doc| {
            let (doc_start, doc_end) = span_bounds(doc.span);
            vec![Walked {
                kind: syntax_types::kind_bits(Kind::Node(Node::Document)),
                leaf: Leafness::Node,
                start: doc_start,
                end: doc_end,
                children: doc.children.iter().map(walk_child).collect(),
            }]
        },
    );
    Walked {
        kind: syntax_types::kind_bits(Kind::Node(Node::SourceFile)),
        leaf: Leafness::Node,
        start: Offset::from(0_u32),
        end: Offset::from(end),
        children,
    }
}
