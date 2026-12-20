//! Implementation of `ExpressionsServicePort`: builds `go/ast` expression and type pieces from a concrete Go tree.

use super::interface::ExpressionsServicePort;
use super::types::Conversion;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::grammar::types::{Concrete, GrammarForm, Index, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::PiecesServicePort;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::PointName;
/// Projects expressions within the caller's syntax discovery pass.
#[derive(Debug)]
pub(super) struct ExpressionsService<I, G, P, D> {
    /// Worker measurement handle.
    instruments: I,
    /// Source positions and syntax from the concrete Go tree.
    grammar: G,
    /// Records discovered nodes and tokens.
    pieces: P,
    /// Projects signatures and parameter fields.
    declarations: D,
}

impl<I: Instruments, G: GrammarServicePort, P: PiecesServicePort, D: DeclarationsServicePort>
    ExpressionsService<I, G, P, D>
{
    /// Retain the worker's collaborators and measurement handle.
    pub(super) const fn new(instruments: I, grammar: G, pieces: P, declarations: D) -> Self {
        Self {
            instruments,
            grammar,
            pieces,
            declarations,
        }
    }

    /// How many type arguments the node `arguments` writes.
    fn arguments_in(&self, tree: &Concrete<'_>, arguments: Index) -> Count {
        Count::from(self.grammar.named(tree, arguments).count())
    }
}

impl<I: Instruments, G: GrammarServicePort, P: PiecesServicePort, D: DeclarationsServicePort>
    ExpressionsServicePort for ExpressionsService<I, G, P, D>
{
    fn union(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let (from, to) = (self.grammar.start(tree, at), self.grammar.ending(tree, at));
        if self.grammar.parent_form(tree, at)
            == crate::domain::grammar::types::ParentForm::Present(GrammarForm::Interface)
        {
            self.pieces.node(pieces, Node::Field, from, to);
        }
        for member in self.grammar.named(tree, at).skip(1) {
            self.pieces.node(
                pieces,
                Node::BinaryExpr,
                from,
                self.grammar.ending(tree, member),
            );
        }
    }

    fn generic_type(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let count = Option::from(self.grammar.field(tree, at, Role::TypeArguments))
            .map_or(Count::from(1_usize), |arguments| {
                self.arguments_in(tree, arguments)
            });
        self.pieces.node(
            pieces,
            instance(count),
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn instantiation(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let count = Count::from(usize::from(self.grammar.named_count(tree, at)).saturating_sub(1));
        self.pieces.node(
            pieces,
            instance(count),
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn call(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, shape: Conversion) {
        let (from, to) = (self.grammar.start(tree, at), self.grammar.ending(tree, at));
        let mut called = from;
        if shape == Conversion::Written {
            let mut kind = Option::from(self.grammar.field(tree, at, Role::Type));
            while let Some(pointer) = kind
                .filter(|each| self.grammar.form(tree, *each) == GrammarForm::Node(Node::StarExpr))
            {
                self.pieces.node(
                    pieces,
                    Node::StarExpr,
                    self.grammar.start(tree, pointer),
                    to,
                );
                pieces.consumed.push(pointer);
                kind = self.grammar.named(tree, pointer).last();
                called = kind.map_or(called, |each| self.grammar.start(tree, each));
            }
        }
        self.pieces.node(pieces, Node::CallExpr, called, to);
        if let crate::domain::grammar::types::GrammarNode::Present(arguments) =
            self.grammar.field(tree, at, Role::TypeArguments)
        {
            self.pieces.node(
                pieces,
                instance(self.arguments_in(tree, arguments)),
                from,
                self.grammar.ending(tree, arguments),
            );
        }
    }

    fn unary(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let star = Option::from(self.grammar.first(tree, at))
            .is_some_and(|each| self.grammar.form(tree, each) == GrammarForm::Spelled(Token::Mul));
        let kind = if star {
            Node::StarExpr
        } else {
            Node::UnaryExpr
        };
        self.pieces.node(
            pieces,
            kind,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn interface(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionsService.interface)
        )));
        let to = self.grammar.ending(tree, at);
        self.pieces.node(
            pieces,
            Node::InterfaceType,
            self.grammar.start(tree, at),
            to,
        );
        if let crate::domain::grammar::types::GrammarNode::Present(open) =
            self.grammar.spelled(tree, at, Token::Lbrace)
        {
            self.pieces
                .node(pieces, Node::FieldList, self.grammar.start(tree, open), to);
        }
        self.instruments.leave(mark, &[]);
    }

    fn field_declaration(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let to = self.grammar.ending(tree, at);
        self.pieces
            .node(pieces, Node::Field, self.grammar.start(tree, at), to);
        if let (Some(star), Some(kind)) = (
            Option::from(self.grammar.first(tree, at))
                .filter(|each| self.grammar.form(tree, *each) == GrammarForm::Spelled(Token::Mul)),
            Option::from(self.grammar.field(tree, at, Role::Type)),
        ) {
            self.pieces.node(
                pieces,
                Node::StarExpr,
                self.grammar.start(tree, star),
                self.grammar.ending(tree, kind),
            );
        }
    }

    fn variadic_parameter(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.pieces.node(
            pieces,
            Node::Field,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        self.declarations.variadic(tree, pieces, at);
    }

    fn implicit_array(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        self.pieces.node(
            pieces,
            Node::ArrayType,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
        if let crate::domain::grammar::types::GrammarNode::Present(dots) =
            self.grammar.spelled(tree, at, Token::Ellipsis)
        {
            self.pieces.node(
                pieces,
                Node::Ellipsis,
                self.grammar.start(tree, dots),
                self.grammar.stop(tree, dots),
            );
        }
    }

    fn elements(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        if self.grammar.parent_form(tree, at)
            != crate::domain::grammar::types::ParentForm::Present(GrammarForm::Node(
                Node::CompositeLit,
            ))
        {
            self.pieces.node(
                pieces,
                Node::CompositeLit,
                self.grammar.start(tree, at),
                self.grammar.ending(tree, at),
            );
        }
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
