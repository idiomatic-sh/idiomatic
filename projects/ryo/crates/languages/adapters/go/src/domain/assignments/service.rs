//! Implementation of `Assignments`.

use super::interface::Assignments;
use super::types::Operator;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{before, kind, nodes, tokens};
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// Stateless service implementing `Assignments`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AssignmentsService;

/// Whether `token` is the operator of an assignment: `=`, `:=` or an operator with `=`.
fn assigns(token: Token) -> Option<Token> {
    matches!(
        token,
        Token::Assign
            | Token::Define
            | Token::AddAssign
            | Token::SubAssign
            | Token::MulAssign
            | Token::QuoAssign
            | Token::RemAssign
            | Token::AndAssign
            | Token::OrAssign
            | Token::XorAssign
            | Token::ShlAssign
            | Token::ShrAssign
            | Token::AndNotAssign
    )
    .then_some(token)
}

impl Assignments for AssignmentsService {
    fn operator(&self, tree: &WalkedTree<'_>, at: Position) -> Option<Operator> {
        tokens(tree, at)
            .find_map(|each| assigns(each.token).map(|token| Operator { at: each.at, token }))
    }

    fn left<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let keyword = (kind(tree, at) == Kind::Node(Node::RangeStmt))
            .then(|| tokens(tree, at).find(|each| each.token == Token::Range))
            .flatten()
            .map(|each| each.at);
        let stop = self.operator(tree, at).map(|each| each.at).filter(|place| {
            keyword.is_none_or(|range| before(tree, *place, range) == SiblingOrder::Before)
        });
        nodes(tree, at).take_while(move |each| {
            stop.is_some_and(|stop| before(tree, *each, stop) == SiblingOrder::Before)
        })
    }

    fn right<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let stop = self.operator(tree, at).map(|each| each.at);
        nodes(tree, at).filter(move |each| {
            stop.is_some_and(|stop| before(tree, stop, *each) == SiblingOrder::Before)
        })
    }
}
