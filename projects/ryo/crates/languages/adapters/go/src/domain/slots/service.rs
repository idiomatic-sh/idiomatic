//! Implementation of `Slots`.

use super::interface::Slots;
use super::types::{FieldSlot, Referencing};
use crate::domain::assignments::interface::Assignments as _;
use crate::domain::assignments::service::AssignmentsService;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::go_names::types::Dottedness;
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::Roles as _;
use crate::domain::roles::service::RolesService;
use crate::domain::signatures::interface::Signatures as _;
use crate::domain::signatures::service::SignaturesService;
use crate::domain::specs::interface::Specs as _;
use crate::domain::specs::service::SpecsService;
use crate::domain::syntax::service::{kind, nodes, parent};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// Stateless service implementing `Slots`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SlotsService;

/// The name of the function whose function type is at `function_type`.
fn signature_name(tree: &WalkedTree<'_>, function_type: Position) -> Option<Position> {
    SignaturesService
        .signature(tree, parent(tree, function_type))
        .name
}

/// Whether the assignment or `range` clause at `at` declares what it assigns to: it uses `:=`.
fn defines(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    AssignmentsService
        .operator(tree, at)
        .filter(|each| each.token == Token::Define)
        .map(|each| each.at)
}

/// The selection at `at` when it is the longest dotted name there: it is no operand of another selection.
fn longest(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    let above = parent(tree, at);
    (!(kind(tree, above) == Kind::Node(Node::SelectorExpr)
        && nodes(tree, above).next() == Some(at)))
    .then_some(at)
}

impl Slots for SlotsService {
    fn slot_of(&self, tree: &WalkedTree<'_>, ident: Position) -> FieldSlot {
        let holder = parent(tree, ident);
        let first = || nodes(tree, holder).next() == Some(ident);
        match kind(tree, holder) {
            Kind::Node(Node::File | Node::SelectorExpr | Node::LabeledStmt | Node::BranchStmt) => {
                FieldSlot::Elsewhere
            }
            Kind::Node(Node::Field)
                if RolesService
                    .field_names(tree, holder)
                    .any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::ValueSpec)
                if SpecsService.names(tree, holder).any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::ImportSpec)
                if SpecsService.import_name(tree, holder) == Some(ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::TypeSpec) if SpecsService.name(tree, holder) == Some(ident) => {
                FieldSlot::Declares
            }
            Kind::Node(Node::FuncType) if signature_name(tree, holder) == Some(ident) => {
                FieldSlot::Declares
            }
            Kind::Node(Node::AssignStmt | Node::RangeStmt)
                if defines(tree, holder).is_some()
                    && AssignmentsService
                        .left(tree, holder)
                        .any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::KeyValueExpr)
                if first()
                    && kind(tree, parent(tree, holder)) == Kind::Node(Node::CompositeLit) =>
            {
                FieldSlot::Ambiguous
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => FieldSlot::Uses,
        }
    }

    fn referencing(&self, tree: &WalkedTree<'_>, at: Position) -> Referencing {
        if kind(tree, at) == Kind::Node(Node::SelectorExpr) {
            return if GoNamesService.dottedness(tree, at) == Dottedness::Dotted
                && longest(tree, at).is_some()
            {
                Referencing::Used
            } else {
                Referencing::Other
            };
        }
        match self.slot_of(tree, at) {
            FieldSlot::Uses => Referencing::Used,
            FieldSlot::Ambiguous => Referencing::Unclear,
            FieldSlot::Declares | FieldSlot::Elsewhere => Referencing::Other,
        }
    }
}
