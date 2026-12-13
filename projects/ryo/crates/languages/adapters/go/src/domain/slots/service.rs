//! Implementation of `Slots`.

use super::interface::Slots;
use super::types::{FieldSlot, Referencing};
use crate::domain::definitions::{interface::Definitions, types::Binding};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames;
use crate::domain::go_names::types::{Dottedness, Unresolved};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes;
use crate::domain::syntax::interface::ReadSyntax as _;

use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::Position;
use ryo_language::TreeRead as _;

/// Provider-bound Slots operations.
#[derive(Clone, Debug)]
pub(crate) struct SlotsService<I, A, N, S> {
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected definitions for this provider.
    definitions: A,
    /// Selected names for this provider.
    names: N,
    /// Selected scopes for this provider.
    scopes: S,
}

impl<I: ryo_language::Instruments, A: Definitions, N: GoNames, S: Scopes> SlotsService<I, A, N, S> {
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(instruments: I, definitions: A, names: N, scopes: S) -> Self {
        Self {
            instruments,
            definitions,
            names,
            scopes,
        }
    }
}

/// The selection at `at` when it is the longest dotted name there: it is no operand of another selection.
fn longest(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Position> {
    let above = tree.parent(at);
    (!(tree.kind(above) == Kind::Node(Node::SelectorExpr) && tree.nodes(above).next() == Some(at)))
        .then_some(at)
}

impl<I: ryo_language::Instruments, A: Definitions, N: GoNames, S: Scopes> Slots
    for SlotsService<I, A, N, S>
{
    fn slot_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> FieldSlot {
        let holder = tree.parent(ident);
        let first = || tree.nodes(holder).next() == Some(ident);
        match tree.kind(holder) {
            Kind::Node(Node::File | Node::SelectorExpr | Node::LabeledStmt | Node::BranchStmt) => {
                FieldSlot::Elsewhere
            }
            _ if self.definitions.binding(tree, holder, ident) == Binding::Declared => {
                FieldSlot::Declares
            }
            Kind::Node(Node::KeyValueExpr)
                if first() && tree.kind(tree.parent(holder)) == Kind::Node(Node::CompositeLit) =>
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
        if tree.kind(at) == Kind::Node(Node::SelectorExpr) {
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
                    occurrence: self.scopes.node_id(tree.file, at),
                    owner: self.scopes.owner(tree, at),
                    target,
                    file: tree.file,
                    span: tree.span_of(at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
