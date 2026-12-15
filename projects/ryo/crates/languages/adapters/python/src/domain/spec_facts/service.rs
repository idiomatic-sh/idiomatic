//! The `spec_facts` service: queries over the interpolations of a walked file. An interpolation belongs to the f-string
//! that holds it, through any format spec it stands in; the interpolations of one f-string are numbered in the order they are
//! written, and one that stands in the format spec of another has that one for its parent.

use super::interface::SpecFactsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;

use crate::domain::spec_facts::types::{OwnedField, SpecOrdinal};

use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, kind_bits, kind_of};
use ryo_language::Position;

/// The `spec_facts` concept's implementation.
#[derive(Debug)]
pub(super) struct SpecFactsService<I, G> {
    /// The kit selected by the worker.
    instruments: I,
    /// Selected field index.
    nodes: G,
}

impl<I: ryo_language::Instruments, G: NodeIndexServicePort> SpecFactsService<I, G> {
    /// Bind the worker kit without copying it into any field record.
    pub(super) const fn new(nodes: G, instruments: I) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: ryo_language::Instruments, G: NodeIndexServicePort> SpecFactsServicePort
    for SpecFactsService<I, G>
{
    fn owner(&self, file: &SyntaxFile<'_>, at: Position) -> Option<Position> {
        let mut below = at;
        let mut above = ryo_language::Element::from((file.table, at)).parent;
        while above != below {
            if kind_of(ryo_language::Element::from((file.table, above)).kind)
                == Kind::Node(Node::JoinedStr)
                && ryo_language::Element::from((file.table, above)).field
                    != self.nodes.field_code(Field::FormatSpec)
            {
                return Some(above);
            }
            below = above;
            above = ryo_language::Element::from((file.table, above)).parent;
        }
        None
    }

    fn owned_fields(&self, file: &SyntaxFile<'_>, owned: &mut Vec<OwnedField>) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SpecFactsService.owned_fields)
            )));
        owned.clear();
        for field in &file.table[kind_bits(Kind::Node(Node::FormattedValue))] {
            if let Some(owner) = self.owner(file, *field) {
                owned.push(OwnedField {
                    owner,
                    field: *field,
                });
            }
        }
        owned.sort_unstable();
        self.instruments.leave(mark, &[]);
    }

    fn parent_place(
        &self,
        file: &SyntaxFile<'_>,
        group: &[OwnedField],
        field: OwnedField,
    ) -> Option<SpecOrdinal> {
        let mut above = ryo_language::Element::from((file.table, field.field)).parent;
        loop {
            if above == field.owner {
                return None;
            }
            if let Some(found) = group.iter().position(|each| each.field == above) {
                return Some(SpecOrdinal(found));
            }
            let next = ryo_language::Element::from((file.table, above)).parent;
            if next == above {
                return None;
            }
            above = next;
        }
    }
}
