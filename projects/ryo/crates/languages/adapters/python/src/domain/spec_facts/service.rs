//! The `spec_facts` service: queries over the interpolations of a walked file. An interpolation belongs to the f-string
//! that holds it, through any format spec it stands in; the interpolations of one f-string are numbered in the order they are
//! written, and one that stands in the format spec of another has that one for its parent.

use super::interface::SpecFacts;
use crate::domain::labels::types::Field;
use crate::domain::node_projection::interface::NodePositions;

use crate::domain::spec_facts::types::{OwnedField, SpecOrdinal};

use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Position, TreeRead as _};

/// The `spec_facts` concept's implementation.
#[derive(Debug)]
pub(crate) struct SpecFactsService<I, N> {
    /// Physical field positions.
    nodes: N,
    /// Provider kit.
    instruments: I,
}

impl<I: ryo_language::Instruments, N> SpecFactsService<I, N> {
    /// Keep the provider kit for interpolation ownership scans.
    pub(crate) const fn new(nodes: N, instruments: I) -> Self {
        Self { nodes, instruments }
    }
}

impl<I: ryo_language::Instruments, N: NodePositions> SpecFacts for SpecFactsService<I, N> {
    fn owner(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        let mut below = at;
        let mut above = (file.table).parent_of(at);
        while above != below {
            if kind_of((file.table).kind_of(above)) == Kind::Node(Node::JoinedStr)
                && (file.table).field_of(above) != self.nodes.field_code(Field::FormatSpec)
            {
                return Some(above);
            }
            below = above;
            above = (file.table).parent_of(above);
        }
        None
    }

    fn owned_fields(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        owned: &mut Vec<OwnedField>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SpecFactsService.owned_fields)
            )));
        owned.clear();
        for field in file
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::FormattedValue)))
        {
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
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        group: &[OwnedField],
        field: OwnedField,
    ) -> Option<SpecOrdinal> {
        let mut above = (file.table).parent_of(field.field);
        loop {
            if above == field.owner {
                return None;
            }
            if let Some(found) = group.iter().position(|each| each.field == above) {
                return Some(SpecOrdinal(found));
            }
            let next = (file.table).parent_of(above);
            if next == above {
                return None;
            }
            above = next;
        }
    }
}
