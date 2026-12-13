//! Implementation of `Declarations`: builds `go/ast` declaration pieces from a concrete Go tree.

use super::interface::Declarations;
use super::types::Grouping;
use crate::domain::grammar::interface::Grammar;
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;

/// Projects declarations within the caller's syntax discovery pass.
#[derive(Clone, Debug)]
pub(crate) struct DeclarationsService<I, G, P> {
    /// Instruments selected at provider construction.
    instruments: I,
    /// Navigate the concrete grammar.
    grammar: G,
    /// Record syntax nodes and tokens.
    declaration_pieces: P,
}

impl<I: ryo_language::Instruments, G: Grammar, P: Pieces> DeclarationsService<I, G, P> {
    /// Bind the projection to the worker's instruments and syntax collaborators.
    pub(crate) const fn new(instruments: I, grammar: G, pieces: P) -> Self {
        Self {
            instruments,
            grammar,
            declaration_pieces: pieces,
        }
    }
    /// Where the function type of the signature at `at` ends: after its results, or its parameters.
    fn signature_end(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.grammar
            .field(tree, at, Role::Result)
            .or_else(|| self.grammar.field(tree, at, Role::Parameters))
            .map_or_else(
                || self.grammar.ending(tree, at),
                |each| self.grammar.ending(tree, each),
            )
    }

    /// Finds the results of a function type, which `go/ast` holds in a `FieldList` and a `Field` even when they are one type without
    /// parentheses.
    fn results(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, signature: Index) {
        if let Some(result) = self.grammar.field(tree, signature, Role::Result)
            && self.grammar.form(tree, result) != GrammarForm::Parameters
        {
            let from = self.grammar.start(tree, result);
            let to = self.grammar.ending(tree, result);
            self.declaration_pieces
                .node(pieces, Node::FieldList, from, to);
            self.declaration_pieces.node(pieces, Node::Field, from, to);
        }
    }

    /// Whether the declaration at `at` is a parameter written as a bare type name ahead of named fields sharing its type.
    fn bare(&self, tree: &Concrete<'_>, at: Index, last_named: ByteIndex) -> Option<ByteIndex> {
        let type_is_name = self
            .grammar
            .field(tree, at, Role::Type)
            .map(|each| self.grammar.form(tree, each))
            == Some(GrammarForm::TypeName);
        (self.grammar.form(tree, at) == GrammarForm::Node(Node::Field)
            && self.grammar.start(tree, at) < last_named
            && self.grammar.field(tree, at, Role::Name).is_none()
            && type_is_name)
            .then(|| self.grammar.start(tree, at))
    }

    /// Whether the declaration at `at` is a statement of a block.
    fn is_statement(&self, tree: &Concrete<'_>, at: Index) -> Option<GrammarForm> {
        self.grammar
            .parent_form(tree, at)
            .filter(|each| matches!(each, GrammarForm::StatementList | GrammarForm::Labeled))
    }
}

impl<I: ryo_language::Instruments, G: Grammar, P: Pieces> Declarations
    for DeclarationsService<I, G, P>
{
    fn function(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DeclarationsService.function)
            )));
        self.declaration_pieces.node(
            pieces,
            Node::FuncDecl,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.declaration_pieces.node(
            pieces,
            Node::FuncType,
            self.grammar.start(tree, at),
            self.signature_end(tree, at),
        );
        self.results(tree, pieces, at);
        self.instruments.leave(mark, &[]);
    }

    fn closure(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.declaration_pieces.node(
            pieces,
            Node::FuncLit,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.declaration_pieces.node(
            pieces,
            Node::FuncType,
            self.grammar.start(tree, at),
            self.signature_end(tree, at),
        );
        self.results(tree, pieces, at);
    }

    fn signature(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.declaration_pieces.node(
            pieces,
            Node::FuncType,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.results(tree, pieces, at);
    }

    fn method_element(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.declaration_pieces.node(
            pieces,
            Node::Field,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        let parameters = self
            .grammar
            .field(tree, at, Role::Parameters)
            .map_or(self.grammar.start(tree, at), |each| {
                self.grammar.start(tree, each)
            });
        self.declaration_pieces.node(
            pieces,
            Node::FuncType,
            parameters,
            self.signature_end(tree, at),
        );
        self.results(tree, pieces, at);
    }

    fn variadic(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        if let (Some(dots), Some(kind)) = (
            self.grammar.spelled(tree, at, Token::Ellipsis),
            self.grammar.field(tree, at, Role::Type),
        ) {
            self.declaration_pieces.node(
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
                ) && self.grammar.field(tree, *each, Role::Name).is_some()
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
                self.declaration_pieces.node(
                    pieces,
                    Node::Field,
                    from,
                    self.grammar.ending(tree, child),
                );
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
            self.declaration_pieces
                .node(pieces, Node::DeclStmt, from, to);
        }
        self.declaration_pieces
            .node(pieces, Node::GenDecl, from, to);
    }
}
