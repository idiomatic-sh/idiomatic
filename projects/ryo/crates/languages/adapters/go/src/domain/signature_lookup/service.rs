//! Implementation of `SignatureLookupServicePort`.

use super::interface::SignatureLookupServicePort;
use super::types::{Callable, Listing, Signature};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, children, kind, nodes, parent};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// Whether the list at `list` is written between brackets: the type parameters of a function or a type.
fn bracketed(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    list: Position,
) -> Option<Position> {
    children(tree, list)
        .next()
        .filter(|first| kind(tree, *first) == Kind::Token(Token::Lbrack))
}

/// The parts of the function type at `function_type`.
fn of_type(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    function_type: Position,
) -> Signature {
    let named = nodes(tree, function_type).any(|each| kind(tree, each) == Kind::Node(Node::Ident));
    let mut found = Signature::default();
    let mut passed = false;
    for each in nodes(tree, function_type) {
        if kind(tree, each) == Kind::Node(Node::Ident) {
            found.name = Some(each);
            passed = true;
            continue;
        }
        if kind(tree, each) == Kind::Node(Node::FieldList) {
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

impl<I: ryo_language::Instruments> SignatureLookupServicePort for SignatureLookupService<I> {
    fn signature(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        function: Position,
    ) -> Signature {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SignatureLookupService.signature)
            )),
            || {
                let Some(function_type) = nodes(tree, function)
                    .find(|each| kind(tree, *each) == Kind::Node(Node::FuncType))
                else {
                    return Signature::default();
                };
                let mut found = of_type(tree, function_type);
                found.body = child(tree, function, Kind::Node(Node::BlockStmt));
                found
            },
        )
    }

    fn listing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Listing> {
        let holder = parent(tree, list);
        match kind(tree, holder) {
            Kind::Node(Node::StructType) => Some(Listing::Members),
            Kind::Node(Node::InterfaceType) => Some(Listing::Methods),
            Kind::Node(Node::TypeSpec) => Some(Listing::TypeParameters),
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
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }

    fn callable(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Callable> {
        let function_type = parent(tree, list);
        if kind(tree, function_type) != Kind::Node(Node::FuncType) {
            return None;
        }
        let holder = parent(tree, function_type);
        match kind(tree, holder) {
            Kind::Node(Node::FuncDecl | Node::FuncLit) => Some(Callable { callable: holder }),
            Kind::Node(Node::Field)
                if self.listing(tree, parent(tree, holder)) == Some(Listing::Methods) =>
            {
                Some(Callable { callable: holder })
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }
}

/// Read signatures from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct SignatureLookupService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: ryo_language::Instruments> SignatureLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
