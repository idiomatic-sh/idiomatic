//! Implementation of `SpecLookupServicePort`.

use super::interface::SpecLookupServicePort;
use super::types::{Declares, SpecDeclaration, SpecNode, Underlying};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::ChildTokens;
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::CellsServicePort;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
/// How many names the `ValueSpec` at `spec` declares: one more than the commas before its `=`.
fn name_count(tree: &WalkedTree<'_>, spec: Position) -> Count {
    Count::from(
        1 + ChildTokens::from((tree.table, spec))
            .take_while(|each| each.token != Token::Assign)
            .filter(|each| each.token == Token::Comma)
            .count(),
    )
}

impl<I: Instruments, C: CellsServicePort> SpecLookupServicePort for SpecLookupService<I, C> {
    fn declares(&self, tree: &WalkedTree<'_>, spec: Position) -> SpecDeclaration {
        ChildTokens::from((tree.table, Element::from((tree.table, spec)).parent))
            .find_map(|each| {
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
            .into()
    }

    fn names<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        spec: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        ChildNodes::from((tree.table, spec)).take(usize::from(name_count(tree, spec)))
    }

    fn value_type(&self, tree: &WalkedTree<'_>, spec: Position) -> SpecNode {
        let Some(given) =
            ChildNodes::from((tree.table, spec)).nth(usize::from(name_count(tree, spec)))
        else {
            return SpecNode::Absent;
        };
        match ChildTokens::from((tree.table, spec))
            .find(|each| each.token == Token::Assign)
            .map(|each| each.at)
        {
            Some(assign)
                if SiblingOrder::from((tree.table, assign, given)) == SiblingOrder::Before =>
            {
                SpecNode::Absent
            }
            Some(_) | None => SpecNode::Present(given),
        }
    }

    fn declared_type(&self, tree: &WalkedTree<'_>, spec: Position) -> SpecNode {
        ChildNodes::from((tree.table, spec)).last().into()
    }

    fn underlying(&self, tree: &WalkedTree<'_>, spec: Position) -> Underlying {
        if ChildTokens::from((tree.table, spec))
            .find(|each| each.token == Token::Assign)
            .map(|each| each.at)
            .is_some()
        {
            return Underlying::Alias;
        }
        match Option::from(self.declared_type(tree, spec))
            .map(|each| Kind::from((tree.table, each)))
        {
            Some(Kind::Node(Node::StructType)) => Underlying::Structure,
            Some(Kind::Node(Node::InterfaceType)) => Underlying::Interface,
            Some(Kind::Node(_) | Kind::Token(_) | Kind::Extra(_)) | None => Underlying::Other,
        }
    }

    fn name(&self, tree: &WalkedTree<'_>, spec: Position) -> SpecNode {
        ChildNodes::from((tree.table, spec))
            .next()
            .filter(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::Ident))
            .into()
    }

    fn import_name(&self, tree: &WalkedTree<'_>, spec: Position) -> SpecNode {
        let mut each = ChildNodes::from((tree.table, spec));
        let Some(first) = each.next() else {
            return SpecNode::Absent;
        };
        (each.next().is_some() && Kind::from((tree.table, first)) == Kind::Node(Node::Ident))
            .then_some(first)
            .into()
    }

    fn import_path(&self, tree: &WalkedTree<'_>, spec: Position) -> SpecNode {
        ChildNodes::from((tree.table, spec))
            .find(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::BasicLit))
            .into()
    }

    fn written_as_type(&self, tree: &WalkedTree<'_>, ident: Position) -> SpecNode {
        let above = Element::from((tree.table, ident)).parent;
        let mut siblings = ChildNodes::from((tree.table, above));
        let first = siblings.next();
        let last = ChildNodes::from((tree.table, above)).last();
        let typed = match Kind::from((tree.table, above)) {
            Kind::Node(
                Node::StarExpr | Node::MapType | Node::ChanType | Node::Ellipsis | Node::ArrayType,
            ) => Some(ident),
            Kind::Node(Node::IndexExpr | Node::IndexListExpr | Node::CompositeLit) => first,
            Kind::Node(Node::Field | Node::TypeAssertExpr) => last,
            Kind::Node(Node::TypeSpec) => last.filter(|_| first != last),
            Kind::Node(Node::ValueSpec) => Option::from(self.value_type(tree, above)),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        };
        typed.filter(|each| *each == ident).into()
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
                while Element::from((tree.table, above)).parent != above {
                    above = Element::from((tree.table, above)).parent;
                    if matches!(
                        Kind::from((tree.table, above)),
                        Kind::Node(Node::TypeSpec | Node::FuncDecl)
                    ) {
                        return self.cells.node_id(tree.file, above);
                    }
                }
                self.cells.node_id(tree.file, above)
            },
        )
    }
}

/// Read specs from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct SpecLookupService<I, C> {
    /// Worker recorder.
    instruments: I,
    /// Encoder selected for this worker.
    cells: C,
}
impl<I: Instruments, C: CellsServicePort> SpecLookupService<I, C> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}
