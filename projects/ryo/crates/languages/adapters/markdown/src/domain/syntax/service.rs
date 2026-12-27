//! Markdown grammar vocabulary publication and exact static child-kind closures.

use super::constants::MARKDOWN_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{GrammarClosure, Instruments, NameText, PointName};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub, types);

/// Publishes the Markdown grammar vocabulary and exact static production closures.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker measurement instruments.
    instruments: I,
    /// Ordered field-name vocabulary service.
    fields: F,
}

impl<I: Instruments, F: FieldsServicePort> SyntaxService<I, F> {
    /// Bind worker instruments and field-name service once.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I, F> SyntaxServicePort for SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::Document).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(
                    MARKDOWN_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Exact static child-kind and descendant-kind closures for every Markdown AST production.
fn grammar() -> Vec<GrammarClosure> {
    let lexical: Vec<u16> = Token::iter()
        .map(Kind::Token)
        .chain(Extra::iter().map(Kind::Extra))
        .map(|kind| u16::from(types::kind_bits(kind)))
        .collect();
    let inlines = inline_nodes();
    let blocks = block_nodes();
    let all_non_root = with_lexical(
        Node::iter().filter(|&node| node != Node::Document),
        &lexical,
    );
    let inline_plus_lex = with_lexical(inlines.iter().copied(), &lexical);
    let block_plus_lex = with_lexical(blocks.iter().copied(), &lexical);

    let mut rows = Vec::with_capacity(usize::from(ryo_language::kinds!(@count Node)));
    push_leaf_closures(&mut rows, &lexical);
    push_inline_owner_closures(&mut rows, &inline_plus_lex);
    push_table_closures(&mut rows, &inlines, &lexical);
    rows.push(GrammarClosure {
        root: node_code(Node::List),
        children: with_lexical(core::iter::once(Node::ListItem), &lexical),
        descendants: all_non_root.clone(),
    });
    rows.push(GrammarClosure {
        root: node_code(Node::Document),
        children: block_plus_lex,
        descendants: all_non_root,
    });
    for container in [Node::Blockquote, Node::ListItem, Node::FootnoteDefinition] {
        rows.push(GrammarClosure {
            root: node_code(container),
            children: with_lexical(
                blocks.iter().copied().chain(inlines.iter().copied()),
                &lexical,
            ),
            descendants: with_lexical(
                Node::iter().filter(|&node| node != Node::Document),
                &lexical,
            ),
        });
    }
    rows
}

/// Convert one `Node` variant to its dense `u16` grammar code.
#[inline]
fn node_code(node: Node) -> u16 {
    u16::from(types::kind_bits(Kind::Node(node)))
}

/// Combine node codes with all lexical token/extra codes.
fn with_lexical(nodes: impl Iterator<Item = Node>, lexical: &[u16]) -> Vec<u16> {
    nodes
        .map(node_code)
        .chain(lexical.iter().copied())
        .collect()
}

/// All inline Markdown production kinds.
const fn inline_nodes() -> [Node; 12] {
    [
        Node::Emphasis,
        Node::Strong,
        Node::Strikethrough,
        Node::Link,
        Node::Image,
        Node::InlineCode,
        Node::InlineHtml,
        Node::Text,
        Node::SoftBreak,
        Node::HardBreak,
        Node::FootnoteReference,
        Node::TaskMarker,
    ]
}

/// All block-level Markdown production kinds.
const fn block_nodes() -> [Node; 12] {
    [
        Node::FrontMatter,
        Node::Heading,
        Node::Paragraph,
        Node::Blockquote,
        Node::List,
        Node::FencedCodeBlock,
        Node::IndentedCodeBlock,
        Node::HtmlBlock,
        Node::ThematicBreak,
        Node::Table,
        Node::LinkDefinition,
        Node::FootnoteDefinition,
    ]
}

/// Build one `GrammarClosure` whose direct children and descendants share the same `codes`.
fn uniform_closure(root: Node, codes: &[u16]) -> GrammarClosure {
    GrammarClosure {
        root: node_code(root),
        children: codes.to_vec(),
        descendants: codes.to_vec(),
    }
}

/// Append closures for leaf AST nodes that have no child AST productions.
fn push_leaf_closures(rows: &mut Vec<GrammarClosure>, lexical: &[u16]) {
    for leaf in [
        Node::FrontMatter,
        Node::FencedCodeBlock,
        Node::IndentedCodeBlock,
        Node::HtmlBlock,
        Node::ThematicBreak,
        Node::LinkDefinition,
        Node::InlineCode,
        Node::InlineHtml,
        Node::Text,
        Node::SoftBreak,
        Node::HardBreak,
        Node::FootnoteReference,
        Node::TaskMarker,
    ] {
        rows.push(uniform_closure(leaf, lexical));
    }
}

/// Append closures for nodes whose children and descendants are strictly inline productions.
fn push_inline_owner_closures(rows: &mut Vec<GrammarClosure>, inline_plus_lex: &[u16]) {
    for inline_owner in [
        Node::Heading,
        Node::Paragraph,
        Node::TableCell,
        Node::Emphasis,
        Node::Strong,
        Node::Strikethrough,
        Node::Link,
        Node::Image,
    ] {
        rows.push(uniform_closure(inline_owner, inline_plus_lex));
    }
}

/// Append closures for `Table`, `TableHead`, and `TableRow`.
fn push_table_closures(rows: &mut Vec<GrammarClosure>, inlines: &[Node], lexical: &[u16]) {
    rows.push(GrammarClosure {
        root: node_code(Node::Table),
        children: with_lexical([Node::TableHead, Node::TableRow].into_iter(), lexical),
        descendants: with_lexical(
            [Node::TableHead, Node::TableRow, Node::TableCell]
                .into_iter()
                .chain(inlines.iter().copied()),
            lexical,
        ),
    });
    for row_kind in [Node::TableHead, Node::TableRow] {
        rows.push(GrammarClosure {
            root: node_code(row_kind),
            children: with_lexical(core::iter::once(Node::TableCell), lexical),
            descendants: with_lexical(
                core::iter::once(Node::TableCell).chain(inlines.iter().copied()),
                lexical,
            ),
        });
    }
}
