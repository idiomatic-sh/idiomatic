//! Implementation of `AssignmentsServicePort`.

use super::interface::AssignmentsServicePort;
use super::types::Operator;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::syntax::service::{before, kind, nodes, tokens};
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::Position;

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

/// Worker-bound reader for assignments.
#[derive(Debug)]
pub(super) struct AssignmentsService<I, T, C> {
    /// Worker-selected enclosing scope reader.
    scopes: C,
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected tokens.
    tokens: T,
}
impl<I: ryo_language::Instruments, T: StringTokenServicePort, C: ScopeLookupServicePort>
    AssignmentsService<I, T, C>
{
    /// Bind this reader once for the worker.
    pub(super) const fn new(instruments: I, tokens: T, scopes: C) -> Self {
        Self {
            scopes,
            instruments,
            tokens,
        }
    }
}
impl<I: ryo_language::Instruments, T: StringTokenServicePort, C: ScopeLookupServicePort>
    AssignmentsServicePort for AssignmentsService<I, T, C>
{
    fn operator(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Operator> {
        tokens(tree, at)
            .find_map(|each| assigns(each.token).map(|token| Operator { at: each.at, token }))
    }

    fn left<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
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
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let stop = self.operator(tree, at).map(|each| each.at);
        nodes(tree, at).filter(move |each| {
            stop.is_some_and(|stop| before(tree, stop, *each) == SiblingOrder::Before)
        })
    }

    fn statement_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::AssignsRow> + 'a {
        use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
        use ryo_language::TreeRead as _;
        let measurement = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(StatementWriter.statement_rows)
        )));
        tree.table
            .ids_of_kind(kind_bits(Kind::Node(Node::AssignStmt)))
            .iter()
            .copied()
            .filter(move |&at| {
                let _span = &measurement;
                self.operator(tree, at)
                    .is_some_and(|each| matches!(each.token, Token::Assign | Token::Define))
            })
            .flat_map(move |at| {
                self.left(tree, at)
                    .zip(self.right(tree, at))
                    .filter_map(move |(binding, value)| {
                        if kind(tree, binding) != Kind::Node(Node::Ident)
                            || self.tokens.string_token(tree, value).is_none()
                        {
                            return None;
                        }
                        Some(ryo_language::AssignsRow {
                            occurrence: node_cell(tree, at),
                            binding: node_cell(tree, binding),
                            value: node_cell(tree, value),
                            owner: self.scopes.owner(tree, at),
                            file: tree.file,
                            span: span_of(tree, value),
                        })
                    })
            })
    }
}
