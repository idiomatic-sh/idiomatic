//! Implementation of `Assignments`.

use super::interface::Assignments;
use super::types::Operator;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;

use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use crate::domain::{go_names::interface::GoNames, scopes::interface::Scopes};
use ryo_language::Position;

/// Provider-bound Assignments operations.
#[derive(Clone, Debug)]
pub(crate) struct AssignmentsService<I, N, S> {
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected names for this provider.
    names: N,
    /// Selected scopes for this provider.
    scopes: S,
}

impl<I: ryo_language::Instruments, N: GoNames, S: Scopes> AssignmentsService<I, N, S> {
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(instruments: I, names: N, scopes: S) -> Self {
        Self {
            instruments,
            names,
            scopes,
        }
    }
}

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

impl<I: ryo_language::Instruments, N: GoNames, S: Scopes> Assignments
    for AssignmentsService<I, N, S>
{
    fn operator(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Operator> {
        tree.tokens(at)
            .find_map(|each| assigns(each.token).map(|token| Operator { at: each.at, token }))
    }

    fn left<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let keyword = (tree.kind(at) == Kind::Node(Node::RangeStmt))
            .then(|| tree.tokens(at).find(|each| each.token == Token::Range))
            .flatten()
            .map(|each| each.at);
        let stop = self.operator(tree, at).map(|each| each.at).filter(|place| {
            keyword.is_none_or(|range| tree.before(*place, range) == SiblingOrder::Before)
        });
        tree.nodes(at).take_while(move |each| {
            stop.is_some_and(|stop| tree.before(*each, stop) == SiblingOrder::Before)
        })
    }

    fn right<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let stop = self.operator(tree, at).map(|each| each.at);
        tree.nodes(at).filter(move |each| {
            stop.is_some_and(|stop| tree.before(stop, *each) == SiblingOrder::Before)
        })
    }

    fn statement_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::AssignsRow>,
    ) {
        use crate::domain::syntax::service::kind_bits;
        use ryo_language::TreeRead as _;
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StatementWriter.statement_rows)
            )));
        for &at in tree
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::AssignStmt)))
        {
            if !self
                .operator(tree, at)
                .is_some_and(|each| matches!(each.token, Token::Assign | Token::Define))
            {
                continue;
            }
            for (binding, value) in self.left(tree, at).zip(self.right(tree, at)) {
                if tree.kind(binding) != Kind::Node(Node::Ident)
                    || self.names.string_token(tree, value).is_none()
                {
                    continue;
                }
                rows.write(ryo_language::AssignsRow {
                    occurrence: self.scopes.node_id(tree.file, at),
                    binding: self.scopes.node_id(tree.file, binding),
                    value: self.scopes.node_id(tree.file, value),
                    owner: self.scopes.owner(tree, at),
                    file: tree.file,
                    span: tree.span_of(value),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
