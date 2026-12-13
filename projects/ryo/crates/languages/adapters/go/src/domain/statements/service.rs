//! Implementation of `Statements`: builds `go/ast` statement pieces from a concrete Go tree.

use super::interface::Statements;
use crate::domain::grammar::interface::Grammar;
use crate::domain::grammar::types::{Concrete, GrammarForm, Index, Naming, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;

/// Projects statements within the caller's syntax discovery pass.
#[derive(Debug)]
pub(crate) struct StatementsService<I, G, P> {
    /// Instruments selected at provider construction.
    instruments: I,
    /// Navigate the concrete grammar.
    grammar: G,
    /// Record syntax nodes and tokens.
    statement_pieces: P,
}

impl<I: ryo_language::Instruments, G: Grammar, P: Pieces> StatementsService<I, G, P> {
    /// Bind the projection to the worker's instruments and syntax collaborators.
    pub(crate) const fn new(instruments: I, grammar: G, pieces: P) -> Self {
        Self {
            instruments,
            grammar,
            statement_pieces: pieces,
        }
    }
}

impl<I: ryo_language::Instruments, G: Grammar, P: Pieces> Statements
    for StatementsService<I, G, P>
{
    fn clauses(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, kind: Node, at: Index) {
        let to = self.grammar.ending(tree, at);
        self.statement_pieces
            .node(pieces, kind, self.grammar.start(tree, at), to);
        if let Some(open) = self.grammar.spelled(tree, at, Token::Lbrace) {
            self.statement_pieces
                .node(pieces, Node::BlockStmt, self.grammar.start(tree, open), to);
        }
    }

    fn type_switch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StatementsService.type_switch)
            )));
        self.clauses(tree, pieces, Node::TypeSwitchStmt, at);
        let Some(value) = self.grammar.field(tree, at, Role::Value) else {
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
        let alias = self.grammar.field(tree, at, Role::Alias);
        let from = alias.map_or_else(
            || self.grammar.start(tree, value),
            |each| self.grammar.start(tree, each),
        );
        let header = if alias.is_some() {
            Node::AssignStmt
        } else {
            Node::ExprStmt
        };
        self.statement_pieces.node(pieces, header, from, close);
        self.statement_pieces.node(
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
        self.statement_pieces.node(
            pieces,
            kind,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn receive(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let kind = if self.grammar.field(tree, at, Role::Left).is_some() {
            Node::AssignStmt
        } else {
            Node::ExprStmt
        };
        self.statement_pieces.node(
            pieces,
            kind,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }

    fn labeled(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let to = self.grammar.ending(tree, at);
        self.statement_pieces
            .node(pieces, Node::LabeledStmt, self.grammar.start(tree, at), to);
        if self.grammar.empty_label(tree, at).is_some() {
            self.statement_pieces.node(pieces, Node::EmptyStmt, to, to);
        }
    }

    fn branch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, jump: Token) {
        let (from, to) = (self.grammar.start(tree, at), self.grammar.ending(tree, at));
        self.statement_pieces
            .node(pieces, Node::BranchStmt, from, to);
        if usize::from(self.grammar.child_count(tree, at)) == 0 {
            self.statement_pieces.token(pieces, jump, from, to);
        }
    }
}
