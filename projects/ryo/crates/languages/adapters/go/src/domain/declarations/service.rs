//! Implementation of `DeclarationsServicePort`: builds `go/ast` declaration pieces from a concrete Go tree.

use super::interface::DeclarationsServicePort;
use super::types::Grouping;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::NodePiecesServicePort;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::PointName;
/// Projects declarations within the caller's syntax discovery pass.
#[derive(Clone, Debug)]
pub(super) struct DeclarationsService<I, G, P> {
    /// Worker measurement handle.
    instruments: I,
    /// Source positions and syntax from the concrete Go tree.
    grammar: G,
    /// Records discovered nodes and tokens.
    nodes: P,
}

impl<I: Instruments, G: GrammarServicePort, P: NodePiecesServicePort> DeclarationsService<I, G, P> {
    /// Retain the worker's collaborators and measurement handle.
    pub(super) const fn new(instruments: I, grammar: G, pieces: P) -> Self {
        Self {
            instruments,
            grammar,
            nodes: pieces,
        }
    }

    /// Where the function type of the signature at `at` ends: after its results, or its parameters.
    fn signature_end(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        Option::from(self.grammar.field(tree, at, Role::Result))
            .or_else(|| Option::from(self.grammar.field(tree, at, Role::Parameters)))
            .map_or_else(
                || self.grammar.ending(tree, at),
                |each| self.grammar.ending(tree, each),
            )
    }

    /// Finds the results of a function type, which `go/ast` holds in a `FieldList` and a `Field` even when they are one type without
    /// parentheses.
    fn results(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, signature: Index) {
        if let crate::domain::grammar::types::GrammarNode::Present(result) =
            self.grammar.field(tree, signature, Role::Result)
            && self.grammar.form(tree, result) != GrammarForm::Parameters
        {
            self.nodes.over(pieces, tree, Node::FieldList, result);
            self.nodes.over(pieces, tree, Node::Field, result);
        }
    }

    /// Whether the declaration at `at` is a parameter written as a bare type name ahead of named fields sharing its type.
    fn bare(&self, tree: &Concrete<'_>, at: Index, last_named: ByteIndex) -> Option<ByteIndex> {
        let type_is_name = Option::from(self.grammar.field(tree, at, Role::Type))
            .map(|each| self.grammar.form(tree, each))
            == Some(GrammarForm::TypeName);
        (self.grammar.form(tree, at) == GrammarForm::Node(Node::Field)
            && self.grammar.start(tree, at) < last_named
            && matches!(
                self.grammar.field(tree, at, Role::Name),
                crate::domain::grammar::types::GrammarNode::Absent
            )
            && type_is_name)
            .then(|| self.grammar.start(tree, at))
    }

    /// Whether the declaration at `at` is a statement of a block.
    fn is_statement(&self, tree: &Concrete<'_>, at: Index) -> Option<GrammarForm> {
        Option::from(self.grammar.parent_form(tree, at))
            .filter(|each| matches!(each, GrammarForm::StatementList | GrammarForm::Labeled))
    }
}

impl<I: Instruments, G: GrammarServicePort, P: NodePiecesServicePort> DeclarationsServicePort
    for DeclarationsService<I, G, P>
{
    fn function(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationsService.function)
        )));
        self.nodes.node(
            pieces,
            Node::FuncDecl,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.nodes.node(
            pieces,
            Node::FuncType,
            self.grammar.start(tree, at),
            self.signature_end(tree, at),
        );
        self.results(tree, pieces, at);
        self.instruments.leave(mark, &[]);
    }

    fn closure(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.nodes.node(
            pieces,
            Node::FuncLit,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.nodes.node(
            pieces,
            Node::FuncType,
            self.grammar.start(tree, at),
            self.signature_end(tree, at),
        );
        self.results(tree, pieces, at);
    }

    fn signature(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.nodes.node(
            pieces,
            Node::FuncType,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.results(tree, pieces, at);
    }

    fn method_element(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.nodes.node(
            pieces,
            Node::Field,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        let parameters = Option::from(self.grammar.field(tree, at, Role::Parameters))
            .map_or(self.grammar.start(tree, at), |each| {
                self.grammar.start(tree, each)
            });
        self.nodes.node(
            pieces,
            Node::FuncType,
            parameters,
            self.signature_end(tree, at),
        );
        self.results(tree, pieces, at);
    }

    fn variadic(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        if let (
            crate::domain::grammar::types::GrammarNode::Present(dots),
            crate::domain::grammar::types::GrammarNode::Present(kind),
        ) = (
            self.grammar.spelled(tree, at, Token::Ellipsis),
            self.grammar.field(tree, at, Role::Type),
        ) {
            self.nodes.node(
                pieces,
                Node::Ellipsis,
                self.grammar.start(tree, dots),
                self.grammar.ending(tree, kind),
            );
        }
    }

    fn fields(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, list: Index) -> Grouping {
        let last_named = self
            .grammar
            .children(tree, list)
            .filter(|each| {
                matches!(
                    self.grammar.form(tree, *each),
                    GrammarForm::Node(Node::Field) | GrammarForm::Variadic
                ) && matches!(
                    self.grammar.field(tree, *each, Role::Name),
                    crate::domain::grammar::types::GrammarNode::Present(_)
                )
            })
            .last()
            .map(|each| self.grammar.start(tree, each));
        let Some(last_named) = last_named else {
            return Grouping::Ungrouped;
        };
        let mut group: Option<ByteIndex> = None;
        for child in self.grammar.children(tree, list) {
            if let Some(from) = self.bare(tree, child, last_named) {
                group = group.or(Some(from));
                continue;
            }
            if matches!(
                self.grammar.form(tree, child),
                GrammarForm::Node(Node::Field) | GrammarForm::Variadic
            ) {
                let from = group
                    .take()
                    .unwrap_or_else(|| self.grammar.start(tree, child));
                self.nodes
                    .node(pieces, Node::Field, from, self.grammar.ending(tree, child));
                if self.grammar.form(tree, child) == GrammarForm::Variadic {
                    self.variadic(tree, pieces, child);
                }
            }
        }
        Grouping::Grouped
    }

    fn declaration(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let (from, to) = (self.grammar.start(tree, at), self.grammar.ending(tree, at));
        if self.grammar.form(tree, at) == GrammarForm::Declaration
            && self.is_statement(tree, at).is_some()
        {
            self.nodes.node(pieces, Node::DeclStmt, from, to);
        }
        self.nodes.node(pieces, Node::GenDecl, from, to);
    }
}
