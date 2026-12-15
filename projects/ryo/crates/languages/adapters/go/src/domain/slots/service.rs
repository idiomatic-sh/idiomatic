//! Implementation of `SlotsServicePort`.
use super::interface::SlotsServicePort;
use super::types::{FieldSlot, Referencing};
use crate::domain::assignments::interface::AssignmentsServicePort;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::go_names::types::{Dottedness, Unresolved};
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use ryo_language::{Instruments, PointName, Position, ReferenceRow};

/// Worker-bound reader for slots.
#[derive(Debug)]
pub(super) struct SlotsService<I, N, A, R, C, H, P> {
    /// Worker traversal shared with the other declaration readers.
    readers: DeclarationReaders<R, C, H, P>,
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected names.
    names: N,
    /// Reader for short declarations and range targets.
    assignments: A,
}
impl<
    I: Instruments,
    N,
    A: AssignmentsServicePort,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> SlotsService<I, N, A, R, C, H, P>
{
    /// Bind this reader once for the worker.
    pub(super) const fn new(
        instruments: I,
        names: N,
        assignments: A,
        readers: DeclarationReaders<R, C, H, P>,
    ) -> Self {
        Self {
            readers,
            instruments,
            names,
            assignments,
        }
    }

    /// The name of the function whose function type is at `function_type`.
    fn signature_name(&self, tree: &WalkedTree<'_>, function_type: Position) -> Option<Position> {
        self.readers
            .signatures
            .signature(tree, syntax::parent(tree, function_type))
            .name
    }
}

/// The selection at `at` when it is the longest dotted name there: it is no operand of another selection.
fn longest(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    let above = syntax::parent(tree, at);
    (!(syntax::kind(tree, above) == Kind::Node(Node::SelectorExpr)
        && syntax::nodes(tree, above).next() == Some(at)))
    .then_some(at)
}

impl<
    I: Instruments,
    N: GoNamesServicePort,
    A: AssignmentsServicePort,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> SlotsServicePort for SlotsService<I, N, A, R, C, H, P>
{
    fn slot_of(&self, tree: &WalkedTree<'_>, ident: Position) -> FieldSlot {
        let holder = syntax::parent(tree, ident);
        let first = || syntax::nodes(tree, holder).next() == Some(ident);
        match syntax::kind(tree, holder) {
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
                if self
                    .assignments
                    .operator(tree, holder)
                    .is_some_and(|each| each.token == Token::Define)
                    && self
                        .assignments
                        .left(tree, holder)
                        .any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::KeyValueExpr)
                if first()
                    && syntax::kind(tree, syntax::parent(tree, holder))
                        == Kind::Node(Node::CompositeLit) =>
            {
                FieldSlot::Ambiguous
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => FieldSlot::Uses,
        }
    }

    fn referencing(&self, tree: &WalkedTree<'_>, at: Position) -> Referencing {
        if syntax::kind(tree, at) == Kind::Node(Node::SelectorExpr) {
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

    fn reference_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = ReferenceRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SlotsService.reference_rows)
        )));
        [Kind::Node(Node::Ident), Kind::Node(Node::SelectorExpr)]
            .into_iter()
            .flat_map(move |wanted| &tree.table[syntax_types::kind_bits(wanted)])
            .filter_map(move |&at| {
                let _span = &measurement;
                let target = match self.referencing(tree, at) {
                    Referencing::Used => self.names.dotted(tree, words, at)?,
                    Referencing::Unclear => self.names.unknown(Unresolved::AmbiguousKey),
                    Referencing::Other => return None,
                };
                Some(ReferenceRow {
                    occurrence: syntax::node_cell(tree, at),
                    owner: self.readers.scopes.owner(tree, at),
                    target,
                    file: tree.file,
                    span: syntax::span_of(tree, at),
                })
            })
    }
}
