//! Rust syntax vocabulary and static grammar closures.

use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::GrammarClosure;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::{FieldNames, WalkVocabulary};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(crate), types);

/// Publishes the ordered Rust vocabulary under the worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, K> {
    /// Measuring kit injected at worker construction.
    instruments: I,
    /// Field vocabulary supplier from the selected field classifier.
    fields: K,
}

impl<I, K> SyntaxService<I, K>
where
    I: Instruments,
    K: Fn() -> FieldNames,
{
    /// Bind the instruments and field vocabulary supplier for this worker.
    pub(super) const fn new(instruments: I, fields: K) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I, K> SyntaxServicePort for SyntaxService<I, K>
where
    I: Instruments,
    K: Fn() -> FieldNames + Send + Sync + 'static,
{
    type Instruments = I;

    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::SourceFile).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: (self.fields)(),
                fixed: FixedNames(Vec::new()),
            })
    }
}

/// Static bounds for the native grammar. Include trivia and contextual tokens
/// independently of the enclosing node's spelling.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
    let kinds = |nodes: &[Node]| {
        nodes
            .iter()
            .copied()
            .map(Kind::Node)
            .chain(Token::iter().map(Kind::Token))
            .chain(Extra::iter().map(Kind::Extra))
            .map(|kind| u16::from(types::kind_bits(kind)))
            .collect::<Vec<_>>()
    };
    let mut rows = Vec::new();
    let mut closed = |root, children: &[Node], descendants: &[Node]| {
        rows.push(GrammarClosure {
            root: code(root),
            children: kinds(children),
            descendants: kinds(descendants),
        });
    };

    for node in [Node::Name, Node::NameRef, Node::Lifetime, Node::Abi] {
        closed(node, &[], &[]);
    }
    closed(Node::TokenTree, &[Node::TokenTree], &[Node::TokenTree]);
    let paths = [
        Node::UseTree,
        Node::UseTreeList,
        Node::Path,
        Node::PathSegment,
        Node::NameRef,
        Node::Rename,
        Node::Name,
    ];
    closed(
        Node::UseTree,
        &[Node::Path, Node::UseTreeList, Node::Rename],
        &paths,
    );
    closed(Node::UseTreeList, &[Node::UseTree], &paths);
    // Attribute values accept expressions and types admit const blocks,
    // so either can contain items, including other attributed declarations.
    let nested = Node::iter()
        .filter(|node| *node != Node::SourceFile)
        .collect::<Vec<_>>();
    closed(
        Node::Use,
        &[Node::Attr, Node::Visibility, Node::UseTree],
        &nested,
    );
    closed(
        Node::Attr,
        &[
            Node::CfgAttrMeta,
            Node::CfgMeta,
            Node::KeyValueMeta,
            Node::PathMeta,
            Node::TokenTreeMeta,
            Node::UnsafeMeta,
        ],
        &nested,
    );
    closed(Node::TypeAlias, &nested, &nested);
    closed(Node::WhereClause, &[Node::WherePred], &nested);
    closed(
        Node::GenericParamList,
        &[Node::TypeParam, Node::LifetimeParam, Node::ConstParam],
        &nested,
    );
    rows
}
