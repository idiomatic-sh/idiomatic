//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and classifies comments.
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Element;
use ryo_language::ElementForm;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::GrammarClosure;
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
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub, types);

/// Builds the ordered names under the registering worker's instruments.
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
            roots: vec![<&str>::from(Node::Program).into()],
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

    for node in [
        Node::Literal,
        Node::EmptyStatement,
        Node::DebuggerStatement,
        Node::ThisExpression,
        Node::Super,
        Node::JSXIdentifier,
        Node::PrivateIdentifier,
        Node::TSAnyKeyword,
        Node::TSBigIntKeyword,
        Node::TSBooleanKeyword,
        Node::TSIntrinsicKeyword,
        Node::TSNeverKeyword,
        Node::TSNullKeyword,
        Node::TSNumberKeyword,
        Node::TSObjectKeyword,
        Node::TSStringKeyword,
        Node::TSSymbolKeyword,
        Node::TSUndefinedKeyword,
        Node::TSUnknownKeyword,
        Node::TSVoidKeyword,
    ] {
        closed(node, &[], &[]);
    }
    let names = [
        Node::TSQualifiedName,
        Node::Identifier,
        Node::ThisExpression,
    ];
    closed(Node::TSQualifiedName, &names, &names);

    // Computed property names in types can contain arbitrary expressions,
    // including function bodies. Only the program root is impossible there.
    let nested = Node::iter()
        .filter(|node| *node != Node::Program)
        .collect::<Vec<_>>();
    closed(Node::TSTypeAnnotation, &nested, &nested);
    closed(Node::TSTypeAliasDeclaration, &nested, &nested);
    closed(Node::TSTypeParameterInstantiation, &nested, &nested);
    closed(
        Node::TSTypeParameterDeclaration,
        &[Node::TSTypeParameter],
        &nested,
    );
    closed(
        Node::TSTypeReference,
        &[
            Node::TSQualifiedName,
            Node::Identifier,
            Node::ThisExpression,
            Node::TSTypeParameterInstantiation,
        ],
        &nested,
    );
    closed(
        Node::TSInterfaceDeclaration,
        &[
            Node::Identifier,
            Node::TSTypeParameterDeclaration,
            Node::TSInterfaceHeritage,
            Node::TSInterfaceBody,
        ],
        &nested,
    );

    // These productions constrain only direct children.
    let all = Node::iter().collect::<Vec<_>>();
    closed(Node::VariableDeclaration, &[Node::VariableDeclarator], &all);
    closed(
        Node::TryStatement,
        &[Node::BlockStatement, Node::CatchClause],
        &all,
    );
    closed(
        Node::Identifier,
        &[Node::Decorator, Node::TSTypeAnnotation],
        &all,
    );
    for node in [
        Node::MetaProperty,
        Node::BreakStatement,
        Node::ContinueStatement,
    ] {
        closed(node, &[Node::Identifier], &all);
    }
    rows
}
