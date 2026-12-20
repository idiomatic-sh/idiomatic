//! Implementation of `StatementsServicePort`: builds `go/ast` statement pieces from a concrete Go tree.

use super::interface::StatementsServicePort;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::grammar::types::{Concrete, GrammarForm, Index, Naming, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::PiecesServicePort;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::PointName;
/// Projects statements within the caller's syntax discovery pass.
#[derive(Debug)]
pub(super) struct StatementsService<I, G, P> {
    /// Worker measurement handle.
    instruments: I,
    /// Source positions and syntax from the concrete Go tree.
    grammar: G,
    /// Records discovered nodes and tokens.
    pieces: P,
}

impl<I: Instruments, G: GrammarServicePort, P: PiecesServicePort> StatementsService<I, G, P> {
    /// Retain the worker's collaborators and measurement handle.
    pub(super) const fn new(instruments: I, grammar: G, pieces: P) -> Self {
        Self {
            instruments,
            grammar,
            pieces,
        }
    }
}

impl<I: Instruments, G: GrammarServicePort, P: PiecesServicePort> StatementsServicePort
    for StatementsService<I, G, P>
{
    fn clauses(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, kind: Node, at: Index) {
        let to = self.grammar.ending(tree, at);
        self.pieces
            .node(pieces, kind, self.grammar.start(tree, at), to);
        if let crate::domain::grammar::types::GrammarNode::Present(open) =
            self.grammar.spelled(tree, at, Token::Lbrace)
        {
            self.pieces
                .node(pieces, Node::BlockStmt, self.grammar.start(tree, open), to);
        }
    }

    fn type_switch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(StatementsService.type_switch)
        )));
        self.clauses(tree, pieces, Node::TypeSwitchStmt, at);
        let crate::domain::grammar::types::GrammarNode::Present(value) =
            self.grammar.field(tree, at, Role::Value)
        else {
            self.instruments.leave(mark, &[]);
            return;
        };
        let close = self
            .grammar
            .children(tree, at)
            .skip_while(|each| self.grammar.start(tree, *each) < self.grammar.stop(tree, value))
            .find(|each| {
                self.grammar.raw(tree, *each).naming == Naming::Anonymous
                    && self.grammar.form(tree, *each) == GrammarForm::Spelled(Token::Rparen)
            })
            .map_or_else(
                || self.grammar.ending(tree, value),
                |each| self.grammar.stop(tree, each),
            );
        let alias = Option::from(self.grammar.field(tree, at, Role::Alias));
        let from = alias.map_or_else(
            || self.grammar.start(tree, value),
            |each| self.grammar.start(tree, each),
        );
        let header = if alias.is_some() {
            Node::AssignStmt
        } else {
            Node::ExprStmt
        };
        self.pieces.node(pieces, header, from, close);
        self.pieces.node(
            pieces,
            Node::TypeAssertExpr,
            self.grammar.start(tree, value),
            close,
        );
        self.instruments.leave(mark, &[]);
    }

    fn repetition(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let ranges = self
            .grammar
            .children(tree, at)
            .any(|each| self.grammar.form(tree, each) == GrammarForm::RangeClause);
        let kind = if ranges {
            Node::RangeStmt
        } else {
            Node::ForStmt
        };
        self.pieces.node(
            pieces,
            kind,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn receive(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let kind = if matches!(
            self.grammar.field(tree, at, Role::Left),
            crate::domain::grammar::types::GrammarNode::Present(_)
        ) {
            Node::AssignStmt
        } else {
            Node::ExprStmt
        };
        self.pieces.node(
            pieces,
            kind,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn labeled(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let to = self.grammar.ending(tree, at);
        self.pieces
            .node(pieces, Node::LabeledStmt, self.grammar.start(tree, at), to);
        if matches!(
            self.grammar.empty_label(tree, at),
            crate::domain::grammar::types::LabelEnd::Present(_)
        ) {
            self.pieces.node(pieces, Node::EmptyStmt, to, to);
        }
    }

    fn branch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, jump: Token) {
        let (from, to) = (self.grammar.start(tree, at), self.grammar.ending(tree, at));
        self.pieces.node(pieces, Node::BranchStmt, from, to);
        if usize::from(self.grammar.child_count(tree, at)) == 0 {
            self.pieces.token(pieces, jump, from, to);
        }
    }
}
