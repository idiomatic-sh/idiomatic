//! Rust syntax vocabulary and tree navigation.

use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::GrammarClosure;
use strum::IntoEnumIterator as _;

use ryo_language::CellsServicePort as Cells;
use ryo_language::Element;
use ryo_language::ElementForm;

use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NameText;

use ryo_language::NodeId;

use ryo_language::Position;

use ryo_language::TreeLookupServicePort as TreeLookup;

use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

ryo_language::kinds!(@names pub(crate), types);

/// Builds the ordered names under the registering worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, C, Q, K> {
    /// Encoder selected for this provider.
    cells: C,
    /// Field vocabulary from the selected classifier.
    fields: K,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<K: Fn() -> FieldNames, Q: TreeLookup, I: Instruments, C: Cells> SyntaxService<I, C, Q, K> {
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I, cells: C, lookup: Q, fields: K) -> Self {
        Self {
            cells,
            fields,
            lookup,
            instruments,
        }
    }
}

impl<K: Fn() -> FieldNames, Q: TreeLookup, I: Instruments, C: Cells> SyntaxServicePort
    for SyntaxService<I, C, Q, K>
{
    fn node(&self, file: FileId, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.node)
            )
            .into(),
            || self.cells.node_id(file, at),
        )
    }

    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.kind)
            )
            .into(),
            || types::kind_name(types::kind_of(Element::from((table, at)).kind)),
        )
    }

    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.token_text)
            )
            .into(),
            || {
                if self.lookup.form_of(table, at) != ElementForm::Token {
                    return ByteSlice::default();
                }
                let span = Element::from((table, at)).span;
                let (Ok(from), Ok(to)) = (
                    usize::try_from(u32::from(span.start)),
                    usize::try_from(u32::from(span.end)),
                ) else {
                    return ByteSlice::default();
                };
                let bytes = <&[u8]>::from(source);
                ByteSlice::from(bytes.get(from..to).unwrap_or_default())
            },
        )
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: grammar(),
            roots: vec![<&str>::from(Node::SourceFile).into()],
            node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
            kinds: kind_names(&self.instruments),
            fields: (self.fields)(),
            fixed: FixedNames(Vec::new()),
        }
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
