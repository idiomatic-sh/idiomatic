//! TOML grammar vocabulary publication and exact static child-kind closures.

use super::constants::TOML_FIXED_NAMES;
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

/// Build a `GrammarClosure` with `children` and `descendants` plus `lexical`.
fn closure(root: u16, children: &[u16], descendants: &[u16], lexical: &[u16]) -> GrammarClosure {
    GrammarClosure {
        root,
        children: children
            .iter()
            .copied()
            .chain(lexical.iter().copied())
            .collect(),
        descendants: descendants
            .iter()
            .copied()
            .chain(lexical.iter().copied())
            .collect(),
    }
}

/// Exact static child-kind and descendant-kind closures for every TOML AST production.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
    let lexical: Vec<u16> = Token::iter()
        .map(Kind::Token)
        .chain(Extra::iter().map(Kind::Extra))
        .map(|kind| u16::from(types::kind_bits(kind)))
        .collect();
    let values: Vec<u16> = [
        Node::Array,
        Node::InlineTable,
        Node::String,
        Node::Integer,
        Node::Float,
        Node::Boolean,
        Node::Datetime,
    ]
    .into_iter()
    .map(code)
    .collect();
    let inner_desc: Vec<u16> = [Node::Pair, Node::Key, Node::KeySegment]
        .into_iter()
        .map(code)
        .chain(values.iter().copied())
        .collect();
    let doc_desc: Vec<u16> = [Node::Table, Node::ArrayTable]
        .into_iter()
        .map(code)
        .chain(inner_desc.iter().copied())
        .collect();

    let mut rows = Vec::with_capacity(13_usize);
    for leaf in [
        Node::KeySegment,
        Node::String,
        Node::Integer,
        Node::Float,
        Node::Boolean,
        Node::Datetime,
    ] {
        rows.push(closure(code(leaf), &[], &[], &lexical));
    }
    let key_kids = [code(Node::KeySegment)];
    rows.push(closure(code(Node::Key), &key_kids, &key_kids, &lexical));
    rows.push(closure(code(Node::Array), &values, &inner_desc, &lexical));
    let pair_only = [code(Node::Pair)];
    rows.push(closure(
        code(Node::InlineTable),
        &pair_only,
        &inner_desc,
        &lexical,
    ));
    let pair_kids: Vec<u16> = core::iter::once(code(Node::Key))
        .chain(values.iter().copied())
        .collect();
    rows.push(closure(code(Node::Pair), &pair_kids, &inner_desc, &lexical));
    let table_kids = [code(Node::Key), code(Node::Pair)];
    for section in [Node::Table, Node::ArrayTable] {
        rows.push(closure(code(section), &table_kids, &inner_desc, &lexical));
    }
    let doc_kids = [code(Node::Table), code(Node::ArrayTable), code(Node::Pair)];
    rows.push(closure(
        code(Node::Document),
        &doc_kids,
        &doc_desc,
        &lexical,
    ));
    rows
}
