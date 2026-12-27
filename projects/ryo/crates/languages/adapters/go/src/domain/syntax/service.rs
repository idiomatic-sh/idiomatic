//! Go grammar vocabulary and static production closures.

use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{GrammarClosure, Instruments, PointName};
use strum::IntoEnumIterator as _;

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

/// Build one `GrammarClosure` row carrying all Go tokens and extras alongside `children`/`descendants`.
fn closure_row(root: Node, children: &[Node], descendants: &[Node]) -> GrammarClosure {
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
    GrammarClosure {
        root: u16::from(types::kind_bits(Kind::Node(root))),
        children: kinds(children),
        descendants: kinds(descendants),
    }
}

/// Static production closures for Go import declarations and spec lists.
fn push_import_closures(rows: &mut Vec<GrammarClosure>) {
    let spec_children = [
        Node::BlankIdentifier,
        Node::Dot,
        Node::InterpretedStringLiteral,
        Node::PackageIdentifier,
        Node::RawStringLiteral,
    ];
    let spec_desc = [
        Node::BlankIdentifier,
        Node::Dot,
        Node::InterpretedStringLiteral,
        Node::EscapeSequence,
        Node::InterpretedStringLiteralContent,
        Node::PackageIdentifier,
        Node::RawStringLiteral,
        Node::RawStringLiteralContent,
    ];
    let list_desc = [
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
    let decl_desc = [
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
    rows.push(closure_row(Node::ImportSpec, &spec_children, &spec_desc));
    rows.push(closure_row(
        Node::ImportSpecList,
        &[Node::ImportSpec],
        &list_desc,
    ));
    rows.push(closure_row(
        Node::ImportDeclaration,
        &[Node::ImportSpec, Node::ImportSpecList],
        &decl_desc,
    ));
}

/// Static production closures derived directly from `tree-sitter-go 0.25.0`.
fn grammar() -> Vec<GrammarClosure> {
    let mut rows = Vec::new();
    for leaf in [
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
    ] {
        rows.push(closure_row(leaf, &[], &[]));
    }

    rows.push(closure_row(
        Node::PackageClause,
        &[Node::PackageIdentifier],
        &[Node::PackageIdentifier],
    ));
    rows.push(closure_row(
        Node::QualifiedType,
        &[Node::PackageIdentifier, Node::TypeIdentifier],
        &[Node::PackageIdentifier, Node::TypeIdentifier],
    ));
    rows.push(closure_row(
        Node::InterpretedStringLiteral,
        &[Node::EscapeSequence, Node::InterpretedStringLiteralContent],
        &[Node::EscapeSequence, Node::InterpretedStringLiteralContent],
    ));
    rows.push(closure_row(
        Node::RawStringLiteral,
        &[Node::RawStringLiteralContent],
        &[Node::RawStringLiteralContent],
    ));
    push_import_closures(&mut rows);
    for branch in [
        Node::BreakStatement,
        Node::ContinueStatement,
        Node::GotoStatement,
    ] {
        rows.push(closure_row(branch, &[Node::LabelName], &[Node::LabelName]));
    }
    rows
}
