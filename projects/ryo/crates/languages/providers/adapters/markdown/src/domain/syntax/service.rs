//! Markdown grammar vocabulary publication and exact static child-kind closures.

use super::constants::MARKDOWN_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, ClosureRowSpec, LeafClosureSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, NameText, PointName};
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

/// Leaf Markdown AST productions that contain only lexical tokens and extras.
const LEAF_NODES: [Node; 13] = [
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
];

/// Inline-owner Markdown AST productions whose children and descendants are inline nodes.
const INLINE_OWNER_NODES: [Node; 8] = [
    Node::Heading,
    Node::Paragraph,
    Node::TableCell,
    Node::Emphasis,
    Node::Strong,
    Node::Strikethrough,
    Node::Link,
    Node::Image,
];

/// Contiguous kind-code range covering every Markdown lexical token and extra kind.
const LEXICAL_KINDS: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            + ryo_language::kinds!(@count Token)
            + ryo_language::kinds!(@count Extra),
    ),
};

/// Map one Markdown `Node` to its dense vocabulary `KindBits`.
#[inline]
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
}

/// Exact static child-kind and descendant-kind closures for every Markdown AST production.
fn grammar() -> Vec<GrammarClosure> {
    let inlines = inline_nodes();
    let blocks = block_nodes();
    let all_non_root: Vec<Node> = Node::iter()
        .filter(|&node| node != Node::Document)
        .collect();
    let table_descendants: Vec<Node> = [Node::TableHead, Node::TableRow, Node::TableCell]
        .into_iter()
        .chain(inlines)
        .collect();
    let table_row_descendants: Vec<Node> =
        core::iter::once(Node::TableCell).chain(inlines).collect();
    let container_children: Vec<Node> = blocks.into_iter().chain(inlines).collect();
    let row = |root, children: &[Node], descendants: &[Node]| {
        closure_row(node_bits(root), children, descendants, LEXICAL_KINDS)
    };

    let mut rows = Vec::with_capacity(usize::from(ryo_language::kinds!(@count Node)));
    rows.extend(
        LEAF_NODES
            .into_iter()
            .map(|leaf| leaf_closure_row(node_bits(leaf), LEXICAL_KINDS)),
    );
    rows.extend(
        INLINE_OWNER_NODES
            .into_iter()
            .map(|inline_owner| row(inline_owner, &inlines, &inlines)),
    );
    rows.push(row(
        Node::Table,
        &[Node::TableHead, Node::TableRow],
        &table_descendants,
    ));
    for row_kind in [Node::TableHead, Node::TableRow] {
        rows.push(row(row_kind, &[Node::TableCell], &table_row_descendants));
    }
    rows.push(row(Node::List, &[Node::ListItem], &all_non_root));
    rows.push(row(Node::Document, &blocks, &all_non_root));
    rows.extend(
        [Node::Blockquote, Node::ListItem, Node::FootnoteDefinition]
            .into_iter()
            .map(|container| row(container, &container_children, &all_non_root)),
    );
    rows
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

/// Build one non-leaf grammar closure row from node slices and the shared lexical range.
fn closure_row(
    root: KindBits,
    children: &[Node],
    descendants: &[Node],
    lexical: KindRange,
) -> GrammarClosure {
    let child_bits: Vec<KindBits> = children.iter().copied().map(node_bits).collect();
    let desc_bits: Vec<KindBits> = descendants.iter().copied().map(node_bits).collect();
    BuiltGrammarClosure::from(ClosureRowSpec {
        root,
        children: &child_bits,
        descendants: &desc_bits,
        lexical,
    })
    .0
}

/// Build one leaf grammar closure row over the shared lexical range.
fn leaf_closure_row(root: KindBits, lexical: KindRange) -> GrammarClosure {
    BuiltGrammarClosure::from(LeafClosureSpec { root, lexical }).0
}
