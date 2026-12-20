//! Implementation of `SignatureLookupServicePort`.

use super::interface::SignatureLookupServicePort;
use super::types::{Callable, FieldListing, Listing, OwningCallable, Signature};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
/// Whether the list at `list` is written between brackets: the type parameters of a function or a type.
fn bracketed(tree: &WalkedTree<'_>, list: Position) -> Option<Position> {
    Element::from((tree.table, list))
        .children
        .iter()
        .copied()
        .next()
        .filter(|first| Kind::from((tree.table, *first)) == Kind::Token(Token::Lbrack))
}

/// The parts of the function type at `function_type`.
fn of_type(tree: &WalkedTree<'_>, function_type: Position) -> Signature {
    let named = ChildNodes::from((tree.table, function_type))
        .any(|each| Kind::from((tree.table, each)) == Kind::Node(Node::Ident));
    let mut found = Signature::default();
    let mut passed = false;
    for each in ChildNodes::from((tree.table, function_type)) {
        if Kind::from((tree.table, each)) == Kind::Node(Node::Ident) {
            found.name = Some(each);
            passed = true;
            continue;
        }
        if Kind::from((tree.table, each)) == Kind::Node(Node::FieldList) {
            if named && !passed {
                found.receiver = Some(each);
            } else if bracketed(tree, each).is_some() {
                found.type_parameters = Some(each);
            } else if found.parameters.is_none() {
                found.parameters = Some(each);
            } else {
                found.results = Some(each);
            }
        }
    }
    found
}

impl<I: Instruments> SignatureLookupServicePort for SignatureLookupService<I> {
    fn signature(&self, tree: &WalkedTree<'_>, function: Position) -> Signature {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SignatureLookupService.signature)
            )),
            || {
                let Some(function_type) = ChildNodes::from((tree.table, function))
                    .find(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::FuncType))
                else {
                    return Signature::default();
                };
                let mut found = of_type(tree, function_type);
                found.body = Element::from((tree.table, function))
                    .children
                    .iter()
                    .copied()
                    .find(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::BlockStmt));
                found
            },
        )
    }

    fn listing(&self, tree: &WalkedTree<'_>, list: Position) -> FieldListing {
        let holder = Element::from((tree.table, list)).parent;
        match Kind::from((tree.table, holder)) {
            Kind::Node(Node::StructType) => FieldListing::Present(Listing::Members),
            Kind::Node(Node::InterfaceType) => FieldListing::Present(Listing::Methods),
            Kind::Node(Node::TypeSpec) => FieldListing::Present(Listing::TypeParameters),
            Kind::Node(Node::FuncType) => {
                let parts = of_type(tree, holder);
                [
                    (parts.receiver, Listing::Receiver),
                    (parts.type_parameters, Listing::TypeParameters),
                    (parts.parameters, Listing::Parameters),
                    (parts.results, Listing::Results),
                ]
                .into_iter()
                .find(|(place, _)| *place == Some(list))
                .map(|(_, listing)| listing)
                .into()
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => FieldListing::Absent,
        }
    }

    fn callable(&self, tree: &WalkedTree<'_>, list: Position) -> OwningCallable {
        let function_type = Element::from((tree.table, list)).parent;
        if Kind::from((tree.table, function_type)) != Kind::Node(Node::FuncType) {
            return OwningCallable::Absent;
        }
        let holder = Element::from((tree.table, function_type)).parent;
        match Kind::from((tree.table, holder)) {
            Kind::Node(Node::FuncDecl | Node::FuncLit) => {
                OwningCallable::Present(Callable { callable: holder })
            }
            Kind::Node(Node::Field)
                if self.listing(tree, Element::from((tree.table, holder)).parent)
                    == FieldListing::Present(Listing::Methods) =>
            {
                OwningCallable::Present(Callable { callable: holder })
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => OwningCallable::Absent,
        }
    }
}

/// Read signatures from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct SignatureLookupService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: Instruments> SignatureLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
