//! Implementation of `Expressions`: builds `go/ast` expression and type pieces from a concrete Go tree.

use ryo_language::Count;

use super::interface::Expressions;
use super::types::Conversion;
use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::grammar::interface::Grammar as _;
use crate::domain::grammar::service::GrammarService;
use crate::domain::grammar::types::{Concrete, GrammarForm, Index, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces as _;
use crate::domain::pieces::service::PiecesService;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;

/// Projects expressions within the caller's syntax discovery pass.
#[derive(Debug)]
pub(crate) struct ExpressionsService<'i, I> {
    /// Instruments selected by the provider.
    instruments: &'i I,
}

impl<'i, I> ExpressionsService<'i, I> {
    /// Borrow the worker kit for syntax discovery.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

/// The `Index` node `go/ast` makes of an operand and the `count` type arguments after it.
fn instance(count: Count) -> Node {
    if usize::from(count) > 1 {
        Node::IndexListExpr
    } else {
        Node::IndexExpr
    }
}

/// How many type arguments the node `arguments` writes.
fn arguments_in(tree: &Concrete<'_>, arguments: Index) -> Count {
    Count::from(GrammarService.named(tree, arguments).count())
}

impl<I: ryo_language::Instruments> Expressions for ExpressionsService<'_, I> {
    fn union(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let (from, to) = (
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        if GrammarService.parent_form(tree, at) == Some(GrammarForm::Interface) {
            PiecesService.node(pieces, Node::Field, from, to);
        }
        for member in GrammarService.named(tree, at).skip(1) {
            PiecesService.node(
                pieces,
                Node::BinaryExpr,
                from,
                GrammarService.ending(tree, member),
            );
        }
    }

    fn generic_type(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let count = GrammarService
            .field(tree, at, Role::TypeArguments)
            .map_or(Count::from(1_usize), |arguments| {
                arguments_in(tree, arguments)
            });
        PiecesService.node(
            pieces,
            instance(count),
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
    }

    fn instantiation(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let count =
            Count::from(usize::from(GrammarService.named_count(tree, at)).saturating_sub(1));
        PiecesService.node(
            pieces,
            instance(count),
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
    }

    fn call(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, shape: Conversion) {
        let (from, to) = (
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        let mut called = from;
        if shape == Conversion::Written {
            let mut kind = GrammarService.field(tree, at, Role::Type);
            while let Some(pointer) = kind.filter(|each| {
                GrammarService.form(tree, *each) == GrammarForm::Node(Node::StarExpr)
            }) {
                PiecesService.node(
                    pieces,
                    Node::StarExpr,
                    GrammarService.start(tree, pointer),
                    to,
                );
                pieces.consumed.push(pointer);
                kind = GrammarService.named(tree, pointer).last();
                called = kind.map_or(called, |each| GrammarService.start(tree, each));
            }
        }
        PiecesService.node(pieces, Node::CallExpr, called, to);
        if let Some(arguments) = GrammarService.field(tree, at, Role::TypeArguments) {
            PiecesService.node(
                pieces,
                instance(arguments_in(tree, arguments)),
                from,
                GrammarService.ending(tree, arguments),
            );
        }
    }

    fn unary(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let star = GrammarService.first(tree, at).is_some_and(|each| {
            GrammarService.form(tree, each) == GrammarForm::Spelled(Token::Mul)
        });
        let kind = if star {
            Node::StarExpr
        } else {
            Node::UnaryExpr
        };
        PiecesService.node(
            pieces,
            kind,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
    }

    fn interface(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionsService.interface)
            )));
        let to = GrammarService.ending(tree, at);
        PiecesService.node(
            pieces,
            Node::InterfaceType,
            GrammarService.start(tree, at),
            to,
        );
        if let Some(open) = GrammarService.spelled(tree, at, Token::Lbrace) {
            PiecesService.node(
                pieces,
                Node::FieldList,
                GrammarService.start(tree, open),
                to,
            );
        }
        self.instruments.leave(mark, &[]);
    }

    fn field_declaration(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let to = GrammarService.ending(tree, at);
        PiecesService.node(pieces, Node::Field, GrammarService.start(tree, at), to);
        if let (Some(star), Some(kind)) = (
            GrammarService.first(tree, at).filter(|each| {
                GrammarService.form(tree, *each) == GrammarForm::Spelled(Token::Mul)
            }),
            GrammarService.field(tree, at, Role::Type),
        ) {
            PiecesService.node(
                pieces,
                Node::StarExpr,
                GrammarService.start(tree, star),
                GrammarService.ending(tree, kind),
            );
        }
    }

    fn variadic_parameter(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        PiecesService.node(
            pieces,
            Node::Field,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        DeclarationsService::new(self.instruments).variadic(tree, pieces, at);
    }

    fn implicit_array(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        PiecesService.node(
            pieces,
            Node::ArrayType,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        if let Some(dots) = GrammarService.spelled(tree, at, Token::Ellipsis) {
            PiecesService.node(
                pieces,
                Node::Ellipsis,
                GrammarService.start(tree, dots),
                GrammarService.stop(tree, dots),
            );
        }
    }

    fn elements(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        if GrammarService.parent_form(tree, at) != Some(GrammarForm::Node(Node::CompositeLit)) {
            PiecesService.node(
                pieces,
                Node::CompositeLit,
                GrammarService.start(tree, at),
                GrammarService.ending(tree, at),
            );
        }
    }
}
