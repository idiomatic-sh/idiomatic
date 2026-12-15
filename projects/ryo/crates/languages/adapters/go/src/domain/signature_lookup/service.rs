//! Implementation of `SignatureLookupServicePort`.
use super::interface::SignatureLookupServicePort;
use super::types::{Callable, Listing, Signature};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service as syntax;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Instruments, PointName, Position};

/// Whether the list at `list` is written between brackets: the type parameters of a function or a type.
fn bracketed(tree: &WalkedTree<'_>, list: Position) -> Option<Position> {
    syntax::children(tree, list)
        .next()
        .filter(|first| syntax::kind(tree, *first) == Kind::Token(Token::Lbrack))
}

/// The parts of the function type at `function_type`.
fn of_type(tree: &WalkedTree<'_>, function_type: Position) -> Signature {
    let named = syntax::nodes(tree, function_type)
        .any(|each| syntax::kind(tree, each) == Kind::Node(Node::Ident));
    let mut found = Signature::default();
    let mut passed = false;
    for each in syntax::nodes(tree, function_type) {
        if syntax::kind(tree, each) == Kind::Node(Node::Ident) {
            found.name = Some(each);
            passed = true;
            continue;
        }
        if syntax::kind(tree, each) == Kind::Node(Node::FieldList) {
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
                let Some(function_type) = syntax::nodes(tree, function)
                    .find(|each| syntax::kind(tree, *each) == Kind::Node(Node::FuncType))
                else {
                    return Signature::default();
                };
                let mut found = of_type(tree, function_type);
                found.body = syntax::child(tree, function, Kind::Node(Node::BlockStmt));
                found
            },
        )
    }

    fn listing(&self, tree: &WalkedTree<'_>, list: Position) -> Option<Listing> {
        let holder = syntax::parent(tree, list);
        match syntax::kind(tree, holder) {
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

    fn callable(&self, tree: &WalkedTree<'_>, list: Position) -> Option<Callable> {
        let function_type = syntax::parent(tree, list);
        if syntax::kind(tree, function_type) != Kind::Node(Node::FuncType) {
            return None;
        }
        let holder = syntax::parent(tree, function_type);
        match syntax::kind(tree, holder) {
            Kind::Node(Node::FuncDecl | Node::FuncLit) => Some(Callable { callable: holder }),
            Kind::Node(Node::Field)
                if self.listing(tree, syntax::parent(tree, holder)) == Some(Listing::Methods) =>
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
impl<I: Instruments> SignatureLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
