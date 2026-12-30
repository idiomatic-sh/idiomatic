//! Go grammar vocabulary and static production closures.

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
use ryo_language::{GrammarClosure, Instruments, KindBits, PointName};

ryo_language::kinds!(@names pub(super), types);

/// Builds the Go grammar vocabulary under the worker's instruments.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker recorder.
    instruments: I,
    /// Ordered Go field vocabulary service.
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
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::SourceFile).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(Vec::new()),
            })
    }
}

/// Direct child node kinds of `ImportSpec`.
const IMPORT_SPEC_CHILDREN: [Node; 5] = [
    Node::BlankIdentifier,
    Node::Dot,
    Node::InterpretedStringLiteral,
    Node::PackageIdentifier,
    Node::RawStringLiteral,
];

/// Descendant node kinds of `ImportSpec`.
const IMPORT_SPEC_DESC: [Node; 8] = [
    Node::BlankIdentifier,
    Node::Dot,
    Node::InterpretedStringLiteral,
    Node::EscapeSequence,
    Node::InterpretedStringLiteralContent,
    Node::PackageIdentifier,
    Node::RawStringLiteral,
    Node::RawStringLiteralContent,
];

/// Descendant node kinds of `ImportSpecList`.
const IMPORT_LIST_DESC: [Node; 9] = [
    Node::ImportSpec,
    Node::BlankIdentifier,
    Node::Dot,
    Node::InterpretedStringLiteral,
    Node::EscapeSequence,
    Node::InterpretedStringLiteralContent,
    Node::PackageIdentifier,
    Node::RawStringLiteral,
    Node::RawStringLiteralContent,
];

/// Descendant node kinds of `ImportDeclaration`.
const IMPORT_DECL_DESC: [Node; 10] = [
    Node::ImportSpec,
    Node::ImportSpecList,
    Node::BlankIdentifier,
    Node::Dot,
    Node::InterpretedStringLiteral,
    Node::EscapeSequence,
    Node::InterpretedStringLiteralContent,
    Node::PackageIdentifier,
    Node::RawStringLiteral,
    Node::RawStringLiteralContent,
];

/// Pure leaf Go AST productions with zero child AST nodes.
const LEAF_NODES: [Node; 20] = [
    Node::BlankIdentifier,
    Node::Dot,
    Node::EmptyStatement,
    Node::EscapeSequence,
    Node::FallthroughStatement,
    Node::False,
    Node::FieldIdentifier,
    Node::FloatLiteral,
    Node::Identifier,
    Node::ImaginaryLiteral,
    Node::IntLiteral,
    Node::InterpretedStringLiteralContent,
    Node::Iota,
    Node::LabelName,
    Node::Nil,
    Node::PackageIdentifier,
    Node::RawStringLiteralContent,
    Node::RuneLiteral,
    Node::True,
    Node::TypeIdentifier,
];

/// Contiguous lexical token and extra kind range for Go.
const LEXICAL_RANGE: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            .saturating_add(ryo_language::kinds!(@count Token))
            .saturating_add(ryo_language::kinds!(@count Extra)),
    ),
};

/// Static production closures derived directly from `tree-sitter-go 0.25.0`.
fn grammar() -> Vec<GrammarClosure> {
    let node_bits = |node| types::kind_bits(Kind::Node(node));
    let mut rows = Vec::with_capacity(32_usize);
    for leaf in LEAF_NODES {
        rows.push(leaf_closure_row(node_bits(leaf), LEXICAL_RANGE));
    }

    rows.push(closure_row(
        node_bits(Node::PackageClause),
        &[Node::PackageIdentifier],
        &[Node::PackageIdentifier],
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::QualifiedType),
        &[Node::PackageIdentifier, Node::TypeIdentifier],
        &[Node::PackageIdentifier, Node::TypeIdentifier],
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::InterpretedStringLiteral),
        &[Node::EscapeSequence, Node::InterpretedStringLiteralContent],
        &[Node::EscapeSequence, Node::InterpretedStringLiteralContent],
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::RawStringLiteral),
        &[Node::RawStringLiteralContent],
        &[Node::RawStringLiteralContent],
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::ImportSpec),
        &IMPORT_SPEC_CHILDREN,
        &IMPORT_SPEC_DESC,
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::ImportSpecList),
        &[Node::ImportSpec],
        &IMPORT_LIST_DESC,
        LEXICAL_RANGE,
    ));
    rows.push(closure_row(
        node_bits(Node::ImportDeclaration),
        &[Node::ImportSpec, Node::ImportSpecList],
        &IMPORT_DECL_DESC,
        LEXICAL_RANGE,
    ));

    for branch in [
        Node::BreakStatement,
        Node::ContinueStatement,
        Node::GotoStatement,
    ] {
        rows.push(closure_row(
            node_bits(branch),
            &[Node::LabelName],
            &[Node::LabelName],
            LEXICAL_RANGE,
        ));
    }
    rows
}

/// Map a Go AST node variant to its dense vocabulary `KindBits`.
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
