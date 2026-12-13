//! Implementation of `Slots`.

use super::interface::Slots;
use super::types::{FieldSlot, Referencing};
use crate::domain::assignments::interface::Assignments as _;
use crate::domain::assignments::service::AssignmentsService;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::go_names::types::{Dottedness, Unresolved};
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::Roles as _;
use crate::domain::roles::service::RolesService;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::signatures::interface::Signatures as _;
use crate::domain::signatures::service::SignaturesService;
use crate::domain::specs::interface::Specs as _;
use crate::domain::specs::service::SpecsService;
use crate::domain::syntax::service::{kind, nodes, parent};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;
use ryo_language::TreeRead as _;

/// Classify identifier slots and write one file's references.
#[derive(Debug)]
pub(crate) struct SlotsService<'i, I> {
    /// Instruments selected when linking the provider.
    instruments: &'i I,
}

impl<'i, I> SlotsService<'i, I> {
    /// Borrow the instruments from the requesting worker.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

/// The name of the function whose function type is at `function_type`.
fn signature_name(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    function_type: Position,
) -> Option<Position> {
    SignaturesService
        .signature(tree, parent(tree, function_type))
        .name
}

/// Whether the assignment or `range` clause at `at` declares what it assigns to: it uses `:=`.
fn defines(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Position> {
    AssignmentsService
        .operator(tree, at)
        .filter(|each| each.token == Token::Define)
        .map(|each| each.at)
}

/// The selection at `at` when it is the longest dotted name there: it is no operand of another selection.
fn longest(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Position> {
    let above = parent(tree, at);
    (!(kind(tree, above) == Kind::Node(Node::SelectorExpr)
        && nodes(tree, above).next() == Some(at)))
    .then_some(at)
}

impl<I: ryo_language::Instruments> Slots for SlotsService<'_, I> {
    fn slot_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> FieldSlot {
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

    fn referencing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Referencing {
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
    fn reference_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SlotsService.reference_rows)
            )));
        for wanted in [Kind::Node(Node::Ident), Kind::Node(Node::SelectorExpr)] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                let target = match self.referencing(tree, at) {
                    Referencing::Used => {
                        let Some(target) = GoNamesService.dotted(tree, words, at) else {
                            continue;
                        };
                        target
                    }
                    Referencing::Unclear => GoNamesService.unknown(Unresolved::AmbiguousKey),
                    Referencing::Other => continue,
                };
                rows.write(ryo_language::ReferenceRow {
                    occurrence: node_cell(tree, at),
                    owner: ScopesService.owner(tree, at),
                    target,
                    file: tree.file,
                    span: span_of(tree, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
