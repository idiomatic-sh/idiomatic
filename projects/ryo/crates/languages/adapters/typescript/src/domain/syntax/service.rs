//! TypeScript grammar vocabulary and static production closure.

use super::constants::FLOW_OPERATORS;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::GrammarClosure;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(super), types);

/// Builds the TypeScript grammar vocabulary under the worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, F> {
    /// Worker recorder.
    instruments: I,
    /// Ordered `ESTree` field vocabulary service.
    fields: F,
}

impl<I: Instruments, F: FieldsServicePort> SyntaxService<I, F> {
    /// Bind worker instruments and field vocabulary once.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I: Instruments, F: FieldsServicePort> SyntaxServicePort for SyntaxService<I, F> {
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                let fixed =
                    FixedNames(FLOW_OPERATORS.iter().copied().map(NameText::from).collect());
                WalkVocabulary {
                    grammar: grammar(),
                    roots: vec![<&str>::from(Node::Program).into()],
                    node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                    kinds: kind_names(&self.instruments),
                    fields: self.fields.names(),
                    fixed,
                }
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
