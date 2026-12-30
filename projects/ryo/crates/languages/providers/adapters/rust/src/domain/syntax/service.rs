//! Rust syntax vocabulary and static grammar closures.

use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::GrammarClosure;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::PointName;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, ClosureRowSpec, LeafClosureSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, KindRange, WalkVocabulary,
};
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

/// Contiguous kind-code range covering every Rust lexical token and extra kind.
const LEXICAL_KINDS: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            + ryo_language::kinds!(@count Token)
            + ryo_language::kinds!(@count Extra),
    ),
};

/// Map one Rust `Node` to its dense vocabulary `KindBits`.
#[inline]
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
}

/// Static bounds for the native grammar. Include trivia and contextual tokens
/// independently of the enclosing node's spelling.
fn grammar() -> Vec<GrammarClosure> {
    let mut rows = Vec::with_capacity(12_usize);
    for node in [Node::Name, Node::NameRef, Node::Lifetime, Node::Abi] {
        rows.push(leaf_closure_row(node_bits(node), LEXICAL_KINDS));
    }
    let mut closed = |root, children: &[Node], descendants: &[Node]| {
        rows.push(closure_row(
            node_bits(root),
            children,
            descendants,
            LEXICAL_KINDS,
        ));
    };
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
