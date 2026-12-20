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
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReferenceRow;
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
            .signature(tree, Element::from((tree.table, function_type)).parent)
            .name
    }
}

/// The selection at `at` when it is the longest dotted name there: it is no operand of another selection.
fn longest(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    let above = Element::from((tree.table, at)).parent;
    (!(Kind::from((tree.table, above)) == Kind::Node(Node::SelectorExpr)
        && ChildNodes::from((tree.table, above)).next() == Some(at)))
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
        let holder = Element::from((tree.table, ident)).parent;
        let first = || ChildNodes::from((tree.table, holder)).next() == Some(ident);
        match Kind::from((tree.table, holder)) {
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
                if self.readers.specs.import_name(tree, holder)
                    == crate::domain::spec_lookup::types::SpecNode::Present(ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::TypeSpec)
                if self.readers.specs.name(tree, holder)
                    == crate::domain::spec_lookup::types::SpecNode::Present(ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::FuncType) if self.signature_name(tree, holder) == Some(ident) => {
                FieldSlot::Declares
            }
            Kind::Node(Node::AssignStmt | Node::RangeStmt)
                if matches!(
                    self.assignments.operator(tree, holder),
                    crate::domain::assignments::types::AssignmentOperator::Present(each)
                        if each.token == Token::Define
                ) && self
                    .assignments
                    .left(tree, holder)
                    .any(|each| each == ident) =>
            {
                FieldSlot::Declares
            }
            Kind::Node(Node::KeyValueExpr)
                if first()
                    && Kind::from((tree.table, Element::from((tree.table, holder)).parent))
                        == Kind::Node(Node::CompositeLit) =>
            {
                FieldSlot::Ambiguous
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => FieldSlot::Uses,
        }
    }

    fn referencing(&self, tree: &WalkedTree<'_>, at: Position) -> Referencing {
        if Kind::from((tree.table, at)) == Kind::Node(Node::SelectorExpr) {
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
                    Referencing::Used => Option::from(self.names.dotted(tree, words, at))?,
                    Referencing::Unclear => self.names.unknown(Unresolved::AmbiguousKey),
                    Referencing::Other => return None,
                };
                Some(ReferenceRow {
                    occurrence: self.names.node(tree, at),
                    owner: self.readers.scopes.owner(tree, at),
                    target,
                    file: tree.file,
                    span: Element::from((tree.table, at)).span,
                })
            })
    }
}
