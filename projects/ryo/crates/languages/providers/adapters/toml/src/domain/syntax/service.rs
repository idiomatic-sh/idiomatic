//! TOML grammar vocabulary publication and exact static child-kind closures.

use super::constants::TOML_FIXED_NAMES;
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

ryo_language::kinds!(@names pub, types);

/// Publishes the TOML grammar vocabulary and exact static production closures.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker measurement instruments.
    instruments: I,
    /// Ordered field-name vocabulary service.
    fields: F,
}

impl<I: Instruments, F> SyntaxService<I, F> {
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
                    TOML_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Contiguous lexical token and extra kind range for TOML.
const LEXICAL_RANGE: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            .saturating_add(ryo_language::kinds!(@count Token))
            .saturating_add(ryo_language::kinds!(@count Extra)),
    ),
};

/// Pure leaf TOML AST productions with zero child AST nodes.
const LEAF_NODES: [Node; 6] = [
    Node::KeySegment,
    Node::String,
    Node::Integer,
    Node::Float,
    Node::Boolean,
    Node::Datetime,
];

/// Direct value node kinds in TOML arrays and key-value pairs.
const VALUES: [Node; 7] = [
    Node::Array,
    Node::InlineTable,
    Node::String,
    Node::Integer,
    Node::Float,
    Node::Boolean,
    Node::Datetime,
];

/// Direct child node kinds of a TOML key-value `Pair`.
const PAIR_CHILDREN: [Node; 8] = [
    Node::Key,
    Node::Array,
    Node::InlineTable,
    Node::String,
    Node::Integer,
    Node::Float,
    Node::Boolean,
    Node::Datetime,
];

/// Descendant node kinds inside TOML tables, arrays, inline tables, and pairs.
const INNER_DESCENDANTS: [Node; 10] = [
    Node::Pair,
    Node::Key,
    Node::KeySegment,
    Node::Array,
    Node::InlineTable,
    Node::String,
    Node::Integer,
    Node::Float,
    Node::Boolean,
    Node::Datetime,
];

/// Descendant node kinds inside a TOML `Document`.
const DOC_DESCENDANTS: [Node; 12] = [
    Node::Table,
    Node::ArrayTable,
    Node::Pair,
    Node::Key,
    Node::KeySegment,
    Node::Array,
    Node::InlineTable,
    Node::String,
    Node::Integer,
    Node::Float,
    Node::Boolean,
    Node::Datetime,
];

/// Exact static child-kind and descendant-kind closures for every TOML AST production.
fn grammar() -> Vec<GrammarClosure> {
    let node_bits = |node| types::kind_bits(Kind::Node(node));
    let mut rows = Vec::with_capacity(13_usize);
    for leaf in LEAF_NODES {
        rows.push(leaf_closure_row(node_bits(leaf), LEXICAL_RANGE));
    }
    rows.push(closure_row(
        node_bits(Node::Key),
        &[Node::KeySegment],
        &[Node::KeySegment],
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::Array),
        &VALUES,
        &INNER_DESCENDANTS,
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::InlineTable),
        &[Node::Pair],
        &INNER_DESCENDANTS,
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::Pair),
        &PAIR_CHILDREN,
        &INNER_DESCENDANTS,
        LEXICAL_RANGE,
    ));
    for section in [Node::Table, Node::ArrayTable] {
        rows.push(closure_row(
            node_bits(section),
            &[Node::Key, Node::Pair],
            &INNER_DESCENDANTS,
            LEXICAL_RANGE,
        ));
    }
    rows.push(closure_row(
        node_bits(Node::Document),
        &[Node::Table, Node::ArrayTable, Node::Pair],
        &DOC_DESCENDANTS,
        LEXICAL_RANGE,
    ));
    rows
}

/// Map a TOML AST node variant to its dense vocabulary `KindBits`.
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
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
