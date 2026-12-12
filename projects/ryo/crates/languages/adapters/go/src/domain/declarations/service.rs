//! Implementation of `Declarations`: builds `go/ast` declaration pieces from a concrete Go tree.

use super::interface::Declarations;
use super::types::Grouping;
use crate::domain::grammar::interface::Grammar as _;
use crate::domain::grammar::service::GrammarService;
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces as _;
use crate::domain::pieces::service::PiecesService;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;

/// Projects declarations within the caller's syntax discovery pass.
#[derive(Debug)]
pub(crate) struct DeclarationsService<'i, I> {
    /// Instruments selected by the provider.
    instruments: &'i I,
}

impl<'i, I> DeclarationsService<'i, I> {
    /// Borrow the worker kit for syntax discovery.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

/// Where the function type of the signature at `at` ends: after its results, or its parameters.
fn signature_end(tree: &Concrete<'_>, at: Index) -> ByteIndex {
    GrammarService
        .field(tree, at, Role::Result)
        .or_else(|| GrammarService.field(tree, at, Role::Parameters))
        .map_or_else(
            || GrammarService.ending(tree, at),
            |each| GrammarService.ending(tree, each),
        )
}

/// Finds the results of a function type, which `go/ast` holds in a `FieldList` and a `Field` even when they are one type without
/// parentheses.
fn results(tree: &Concrete<'_>, pieces: &mut AstPieces, signature: Index) {
    if let Some(result) = GrammarService.field(tree, signature, Role::Result)
        && GrammarService.form(tree, result) != GrammarForm::Parameters
    {
        PiecesService.over(pieces, tree, Node::FieldList, result);
        PiecesService.over(pieces, tree, Node::Field, result);
    }
}

/// Whether the declaration at `at` is a parameter written as a bare type name ahead of named fields sharing its type.
fn bare(tree: &Concrete<'_>, at: Index, last_named: ByteIndex) -> Option<ByteIndex> {
    let type_is_name = GrammarService
        .field(tree, at, Role::Type)
        .map(|each| GrammarService.form(tree, each))
        == Some(GrammarForm::TypeName);
    (GrammarService.form(tree, at) == GrammarForm::Node(Node::Field)
        && GrammarService.start(tree, at) < last_named
        && GrammarService.field(tree, at, Role::Name).is_none()
        && type_is_name)
        .then(|| GrammarService.start(tree, at))
}

/// Whether the declaration at `at` is a statement of a block.
fn is_statement(tree: &Concrete<'_>, at: Index) -> Option<GrammarForm> {
    GrammarService
        .parent_form(tree, at)
        .filter(|each| matches!(each, GrammarForm::StatementList | GrammarForm::Labeled))
}

impl<I: ryo_language::Instruments> Declarations for DeclarationsService<'_, I> {
    fn function(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DeclarationsService.function)
            )));
        PiecesService.node(
            pieces,
            Node::FuncDecl,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        PiecesService.node(
            pieces,
            Node::FuncType,
            GrammarService.start(tree, at),
            signature_end(tree, at),
        );
        results(tree, pieces, at);
        self.instruments.leave(mark, &[]);
    }

    fn closure(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        PiecesService.node(
            pieces,
            Node::FuncLit,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        PiecesService.node(
            pieces,
            Node::FuncType,
            GrammarService.start(tree, at),
            signature_end(tree, at),
        );
        results(tree, pieces, at);
    }

    fn signature(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        PiecesService.node(
            pieces,
            Node::FuncType,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        results(tree, pieces, at);
    }

    fn method_element(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        PiecesService.node(
            pieces,
            Node::Field,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        let parameters = GrammarService
            .field(tree, at, Role::Parameters)
            .map_or(GrammarService.start(tree, at), |each| {
                GrammarService.start(tree, each)
            });
        PiecesService.node(pieces, Node::FuncType, parameters, signature_end(tree, at));
        results(tree, pieces, at);
    }

    fn variadic(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        if let (Some(dots), Some(kind)) = (
            GrammarService.spelled(tree, at, Token::Ellipsis),
            GrammarService.field(tree, at, Role::Type),
        ) {
            PiecesService.node(
                pieces,
                Node::Ellipsis,
                GrammarService.start(tree, dots),
                GrammarService.ending(tree, kind),
            );
        }
    }

    fn fields(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, list: Index) -> Grouping {
        let last_named = GrammarService
            .children(tree, list)
            .filter(|each| {
                matches!(
                    GrammarService.form(tree, *each),
                    GrammarForm::Node(Node::Field) | GrammarForm::Variadic
                ) && GrammarService.field(tree, *each, Role::Name).is_some()
            })
            .last()
            .map(|each| GrammarService.start(tree, each));
        let Some(last_named) = last_named else {
            return Grouping::Ungrouped;
        };
        let mut group: Option<ByteIndex> = None;
        for child in GrammarService.children(tree, list) {
            if let Some(from) = bare(tree, child, last_named) {
                group = group.or(Some(from));
                continue;
            }
            if matches!(
                GrammarService.form(tree, child),
                GrammarForm::Node(Node::Field) | GrammarForm::Variadic
            ) {
                let from = group
                    .take()
                    .unwrap_or_else(|| GrammarService.start(tree, child));
                PiecesService.node(
                    pieces,
                    Node::Field,
                    from,
                    GrammarService.ending(tree, child),
                );
                if GrammarService.form(tree, child) == GrammarForm::Variadic {
                    self.variadic(tree, pieces, child);
                }
            }
        }
        Grouping::Grouped
    }

    fn declaration(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let (from, to) = (
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        if GrammarService.form(tree, at) == GrammarForm::Declaration
            && is_statement(tree, at).is_some()
        {
            PiecesService.node(pieces, Node::DeclStmt, from, to);
        }
        PiecesService.node(pieces, Node::GenDecl, from, to);
    }
}
