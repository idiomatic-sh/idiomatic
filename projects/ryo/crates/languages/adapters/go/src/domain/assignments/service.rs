//! Implementation of `AssignmentsServicePort`.

use super::interface::AssignmentsServicePort;
use super::types::{AssignmentOperator, Operator};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::string_token::types::FoundStringToken;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::ChildTokens;
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::AssignsRow;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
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
impl<I: Instruments, T: StringTokenServicePort, C: ScopeLookupServicePort>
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
impl<I: Instruments, T: StringTokenServicePort, C: ScopeLookupServicePort> AssignmentsServicePort
    for AssignmentsService<I, T, C>
{
    fn operator(&self, tree: &WalkedTree<'_>, at: Position) -> AssignmentOperator {
        ChildTokens::from((tree.table, at))
            .find_map(|each| assigns(each.token).map(|token| Operator { at: each.at, token }))
            .into()
    }

    fn left<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let keyword = (Kind::from((tree.table, at)) == Kind::Node(Node::RangeStmt))
            .then(|| ChildTokens::from((tree.table, at)).find(|each| each.token == Token::Range))
            .flatten()
            .map(|each| each.at);
        let stop = Option::<Operator>::from(self.operator(tree, at))
            .map(|each| each.at)
            .filter(|place| {
                keyword.is_none_or(|range| {
                    SiblingOrder::from((tree.table, *place, range)) == SiblingOrder::Before
                })
            });
        ChildNodes::from((tree.table, at)).take_while(move |each| {
            stop.is_some_and(|stop| {
                SiblingOrder::from((tree.table, *each, stop)) == SiblingOrder::Before
            })
        })
    }

    fn right<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let stop = Option::<Operator>::from(self.operator(tree, at)).map(|each| each.at);
        ChildNodes::from((tree.table, at)).filter(move |each| {
            stop.is_some_and(|stop| {
                SiblingOrder::from((tree.table, stop, *each)) == SiblingOrder::Before
            })
        })
    }

    fn statement_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
    ) -> impl Iterator<Item = AssignsRow> + 'a {
        let rows = tree.table[syntax_types::kind_bits(Kind::Node(Node::AssignStmt))]
            .iter()
            .copied()
            .filter(move |&at| {
                matches!(
                    self.operator(tree, at),
                    AssignmentOperator::Present(Operator {
                        token: Token::Assign | Token::Define,
                        ..
                    })
                )
            })
            .flat_map(move |at| {
                self.left(tree, at)
                    .zip(self.right(tree, at))
                    .filter_map(move |(binding, value)| {
                        if Kind::from((tree.table, binding)) != Kind::Node(Node::Ident)
                            || matches!(
                                self.tokens.string_token(tree, value),
                                FoundStringToken::Absent
                            )
                        {
                            return None;
                        }
                        Some(AssignsRow {
                            occurrence: self.scopes.node(tree, at),
                            binding: self.scopes.node(tree, binding),
                            value: self.scopes.node(tree, value),
                            owner: self.scopes.owner(tree, at),
                            file: tree.file,
                            span: Element::from((tree.table, value)).span,
                        })
                    })
            });
        // One lazy span covers the projection and closes on exhaustion or drop.
        let observer = &self.instruments;
        std::iter::once_with(move || {
            let scope = observer.span(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StatementWriter.statement_rows)
            )));
            rows.inspect(move |_| {
                let _active = &scope;
            })
        })
        .flatten()
    }
}
