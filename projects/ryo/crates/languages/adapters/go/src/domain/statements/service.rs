//! Implementation of `Statements`: builds `go/ast` statement pieces from a concrete Go tree.

use super::interface::Statements;
use crate::domain::grammar::interface::Grammar as _;
use crate::domain::grammar::service::GrammarService;
use crate::domain::grammar::types::{Concrete, GrammarForm, Index, Naming, Role};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces as _;
use crate::domain::pieces::service::PiecesService;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;

/// Projects statements within the caller's syntax discovery pass.
#[derive(Debug)]
pub(crate) struct StatementsService<'i, I> {
    /// Instruments selected by the provider.
    instruments: &'i I,
}

impl<'i, I> StatementsService<'i, I> {
    /// Borrow the worker kit for syntax discovery.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Statements for StatementsService<'_, I> {
    fn clauses(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, kind: Node, at: Index) {
        let to = GrammarService.ending(tree, at);
        PiecesService.node(pieces, kind, GrammarService.start(tree, at), to);
        if let Some(open) = GrammarService.spelled(tree, at, Token::Lbrace) {
            PiecesService.node(
                pieces,
                Node::BlockStmt,
                GrammarService.start(tree, open),
                to,
            );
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
        let Some(value) = GrammarService.field(tree, at, Role::Value) else {
            self.instruments.leave(mark, &[]);
            return;
        };
        let close = GrammarService
            .children(tree, at)
            .skip_while(|each| GrammarService.start(tree, *each) < GrammarService.stop(tree, value))
            .find(|each| {
                GrammarService.raw(tree, *each).naming == Naming::Anonymous
                    && GrammarService.form(tree, *each) == GrammarForm::Spelled(Token::Rparen)
            })
            .map_or_else(
                || GrammarService.ending(tree, value),
                |each| GrammarService.stop(tree, each),
            );
        let alias = GrammarService.field(tree, at, Role::Alias);
        let from = alias.map_or_else(
            || GrammarService.start(tree, value),
            |each| GrammarService.start(tree, each),
        );
        let header = if alias.is_some() {
            Node::AssignStmt
        } else {
            Node::ExprStmt
        };
        PiecesService.node(pieces, header, from, close);
        PiecesService.node(
            pieces,
            Node::TypeAssertExpr,
            GrammarService.start(tree, value),
            close,
        );
        self.instruments.leave(mark, &[]);
    }

    fn repetition(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let ranges = GrammarService
            .children(tree, at)
            .any(|each| GrammarService.form(tree, each) == GrammarForm::RangeClause);
        let kind = if ranges {
            Node::RangeStmt
        } else {
            Node::ForStmt
        };
        PiecesService.node(
            pieces,
            kind,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
    }

    fn receive(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let kind = if GrammarService.field(tree, at, Role::Left).is_some() {
            Node::AssignStmt
        } else {
            Node::ExprStmt
        };
        PiecesService.node(
            pieces,
            kind,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
    }

    fn labeled(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index) {
        let to = GrammarService.ending(tree, at);
        PiecesService.node(
            pieces,
            Node::LabeledStmt,
            GrammarService.start(tree, at),
            to,
        );
        if GrammarService.empty_label(tree, at).is_some() {
            PiecesService.node(pieces, Node::EmptyStmt, to, to);
        }
    }

    fn branch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, jump: Token) {
        let (from, to) = (
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
        PiecesService.node(pieces, Node::BranchStmt, from, to);
        if usize::from(GrammarService.child_count(tree, at)) == 0 {
            PiecesService.token(pieces, jump, from, to);
        }
    }
}
