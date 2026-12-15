//! Implementation of `SpecLookupServicePort`.
use super::interface::SpecLookupServicePort;
use super::types::{Declares, Underlying};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service as syntax;
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::{Count, Instruments, NodeId, PointName, Position};

/// How many names the `ValueSpec` at `spec` declares: one more than the commas before its `=`.
fn name_count(tree: &WalkedTree<'_>, spec: Position) -> Count {
    Count::from(
        1 + syntax::tokens(tree, spec)
            .take_while(|each| each.token != Token::Assign)
            .filter(|each| each.token == Token::Comma)
            .count(),
    )
}

impl<I: Instruments> SpecLookupServicePort for SpecLookupService<I> {
    fn declares(&self, tree: &WalkedTree<'_>, spec: Position) -> Option<Declares> {
        syntax::tokens(tree, syntax::parent(tree, spec)).find_map(|each| {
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
        tree: &'a WalkedTree<'_>,
        spec: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        syntax::nodes(tree, spec).take(usize::from(name_count(tree, spec)))
    }

    fn value_type(&self, tree: &WalkedTree<'_>, spec: Position) -> Option<Position> {
        let given = syntax::nodes(tree, spec).nth(usize::from(name_count(tree, spec)))?;
        match syntax::token(tree, spec, Token::Assign) {
            Some(assign) if syntax::before(tree, assign, given) == SiblingOrder::Before => None,
            Some(_) | None => Some(given),
        }
    }

    fn declared_type(&self, tree: &WalkedTree<'_>, spec: Position) -> Option<Position> {
        syntax::nodes(tree, spec).last()
    }

    fn underlying(&self, tree: &WalkedTree<'_>, spec: Position) -> Underlying {
        if syntax::token(tree, spec, Token::Assign).is_some() {
            return Underlying::Alias;
        }
        match self
            .declared_type(tree, spec)
            .map(|each| syntax::kind(tree, each))
        {
            Some(Kind::Node(Node::StructType)) => Underlying::Structure,
            Some(Kind::Node(Node::InterfaceType)) => Underlying::Interface,
            Some(Kind::Node(_) | Kind::Token(_) | Kind::Extra(_)) | None => Underlying::Other,
        }
    }

    fn name(&self, tree: &WalkedTree<'_>, spec: Position) -> Option<Position> {
        syntax::nodes(tree, spec)
            .next()
            .filter(|each| syntax::kind(tree, *each) == Kind::Node(Node::Ident))
    }

    fn import_name(&self, tree: &WalkedTree<'_>, spec: Position) -> Option<Position> {
        let mut each = syntax::nodes(tree, spec);
        let first = each.next()?;
        (each.next().is_some() && syntax::kind(tree, first) == Kind::Node(Node::Ident))
            .then_some(first)
    }

    fn import_path(&self, tree: &WalkedTree<'_>, spec: Position) -> Option<Position> {
        syntax::nodes(tree, spec)
            .find(|each| syntax::kind(tree, *each) == Kind::Node(Node::BasicLit))
    }

    fn written_as_type(&self, tree: &WalkedTree<'_>, ident: Position) -> Option<Position> {
        let above = syntax::parent(tree, ident);
        let mut siblings = syntax::nodes(tree, above);
        let first = siblings.next();
        let last = syntax::nodes(tree, above).last();
        let typed = match syntax::kind(tree, above) {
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

    fn holder(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SpecLookupService.holder)
            )),
            || {
                let mut above = at;
                while syntax::parent(tree, above) != above {
                    above = syntax::parent(tree, above);
                    if matches!(
                        syntax::kind(tree, above),
                        Kind::Node(Node::TypeSpec | Node::FuncDecl)
                    ) {
                        return syntax::node_cell(tree, above);
                    }
                }
                syntax::node_cell(tree, above)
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
impl<I: Instruments> SpecLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
