//! Implementation of `SpecLookupServicePort`.

use super::interface::SpecLookupServicePort;
use super::types::{Declares, Underlying};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{before, kind, node_cell, nodes, parent, token, tokens};
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::{Count, NodeId, Position};

/// How many names the `ValueSpec` at `spec` declares: one more than the commas before its `=`.
fn name_count(tree: &WalkedTree<'_, impl ryo_language::Instruments>, spec: Position) -> Count {
    Count::from(
        1 + tokens(tree, spec)
            .take_while(|each| each.token != Token::Assign)
            .filter(|each| each.token == Token::Comma)
            .count(),
    )
}

impl<I: ryo_language::Instruments> SpecLookupServicePort for SpecLookupService<I> {
    fn declares(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Declares> {
        tokens(tree, parent(tree, spec)).find_map(|each| {
            if each.token == Token::Const {
                Some(Declares::Constants)
            } else if each.token == Token::Var {
                Some(Declares::Variables)
            } else if each.token == Token::Type {
                Some(Declares::Types)
            } else if each.token == Token::Import {
                Some(Declares::Imports)
            } else {
                None
            }
        })
    }

    fn names<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        nodes(tree, spec).take(usize::from(name_count(tree, spec)))
    }

    fn value_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        let given = nodes(tree, spec).nth(usize::from(name_count(tree, spec)))?;
        match token(tree, spec, Token::Assign) {
            Some(assign) if before(tree, assign, given) == SiblingOrder::Before => None,
            Some(_) | None => Some(given),
        }
    }

    fn declared_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        nodes(tree, spec).last()
    }

    fn underlying(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Underlying {
        if token(tree, spec, Token::Assign).is_some() {
            return Underlying::Alias;
        }
        match self.declared_type(tree, spec).map(|each| kind(tree, each)) {
            Some(Kind::Node(Node::StructType)) => Underlying::Structure,
            Some(Kind::Node(Node::InterfaceType)) => Underlying::Interface,
            Some(Kind::Node(_) | Kind::Token(_) | Kind::Extra(_)) | None => Underlying::Other,
        }
    }

    fn name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        nodes(tree, spec)
            .next()
            .filter(|each| kind(tree, *each) == Kind::Node(Node::Ident))
    }

    fn import_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        let mut each = nodes(tree, spec);
        let first = each.next()?;
        (each.next().is_some() && kind(tree, first) == Kind::Node(Node::Ident)).then_some(first)
    }

    fn import_path(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        nodes(tree, spec).find(|each| kind(tree, *each) == Kind::Node(Node::BasicLit))
    }

    fn written_as_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> Option<Position> {
        let above = parent(tree, ident);
        let mut siblings = nodes(tree, above);
        let first = siblings.next();
        let last = nodes(tree, above).last();
        let typed = match kind(tree, above) {
            Kind::Node(
                Node::StarExpr | Node::MapType | Node::ChanType | Node::Ellipsis | Node::ArrayType,
            ) => Some(ident),
            Kind::Node(Node::IndexExpr | Node::IndexListExpr | Node::CompositeLit) => first,
            Kind::Node(Node::Field | Node::TypeAssertExpr) => last,
            Kind::Node(Node::TypeSpec) => last.filter(|_| first != last),
            Kind::Node(Node::ValueSpec) => self.value_type(tree, above),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        };
        typed.filter(|each| *each == ident)
    }

    fn holder(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SpecLookupService.holder)
            )),
            || {
                let mut above = at;
                while parent(tree, above) != above {
                    above = parent(tree, above);
                    if matches!(
                        kind(tree, above),
                        Kind::Node(Node::TypeSpec | Node::FuncDecl)
                    ) {
                        return node_cell(tree, above);
                    }
                }
                node_cell(tree, above)
            },
        )
    }
}

/// Read specs from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct SpecLookupService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: ryo_language::Instruments> SpecLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
