//! Implementation of `Slots`.

use super::interface::Slots;
use super::types::{FieldSlot, Referencing};
use crate::domain::assignments::interface::Assignments as _;
use crate::domain::assignments::service::AssignmentsService;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::go_names::types::{Dottedness, Unresolved};
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::syntax::service::{kind, nodes, parent};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;
use ryo_language::TreeRead as _;

/// Worker-bound reader for slots.
#[derive(Debug)]
pub(super) struct SlotsService<I, N, R, C, H, P> {
    /// Worker traversal shared with the other declaration readers.
    readers: DeclarationReaders<R, C, H, P>,
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected names.
    names: N,
}
impl<
    I,
    N,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> SlotsService<I, N, R, C, H, P>
{
    /// Bind this reader once for the worker.
    pub(super) const fn new(
        instruments: I,
        names: N,
        readers: DeclarationReaders<R, C, H, P>,
    ) -> Self {
        Self {
            readers,
            instruments,
            names,
        }
    }

    /// The name of the function whose function type is at `function_type`.
    fn signature_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        function_type: Position,
    ) -> Option<Position> {
        self.readers
            .signatures
            .signature(tree, parent(tree, function_type))
            .name
    }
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

impl<
    I: ryo_language::Instruments,
    N: GoNamesServicePort,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> Slots for SlotsService<I, N, R, C, H, P>
{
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
                if self
                    .readers
                    .fields
                    .field_names(tree, holder)
                    .any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::ValueSpec)
                if self
                    .readers
                    .specs
                    .names(tree, holder)
                    .any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::ImportSpec)
                if self.readers.specs.import_name(tree, holder) == Some(ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::TypeSpec) if self.readers.specs.name(tree, holder) == Some(ident) => {
                FieldSlot::Declares
            }
            Kind::Node(Node::FuncType) if self.signature_name(tree, holder) == Some(ident) => {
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
            return if self.names.dottedness(tree, at) == Dottedness::Dotted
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
                        let Some(target) = self.names.dotted(tree, words, at) else {
                            continue;
                        };
                        target
                    }
                    Referencing::Unclear => self.names.unknown(Unresolved::AmbiguousKey),
                    Referencing::Other => continue,
                };
                rows.write(ryo_language::ReferenceRow {
                    occurrence: node_cell(tree, at),
                    owner: self.readers.scopes.owner(tree, at),
                    target,
                    file: tree.file,
                    span: span_of(tree, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
