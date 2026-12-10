//! The `spec_facts` service: free functions over the interpolations of a walked file. An interpolation belongs to the f-string
//! that holds it, through any format spec it stands in; the interpolations of one f-string are numbered in the order they are
//! written, and one that stands in the format spec of another has that one for its parent.

use super::interface::SpecFacts;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::spec_facts::types::{OwnedField, SpecOrdinal};

use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Position, TreeRead as _};

/// The `spec_facts` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpecFactsService;

impl SpecFacts for SpecFactsService {
    fn owner(&self, file: &SyntaxFile<'_>, at: Position) -> Option<Position> {
        let mut below = at;
        let mut above = (file.table).parent_of(at);
        while above != below {
            if kind_of((file.table).kind_of(above)) == Kind::Node(Node::JoinedStr)
                && (file.table).field_of(above) != NodeService.field_code(Field::FormatSpec)
            {
                return Some(above);
            }
            below = above;
            above = (file.table).parent_of(above);
        }
        None
    }

    fn owned_fields(&self, file: &SyntaxFile<'_>, owned: &mut Vec<OwnedField>) {
        owned.clear();
        for field in file
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::FormattedValue)))
        {
            if let Some(owner) = SpecFactsService.owner(file, *field) {
                owned.push(OwnedField {
                    owner,
                    field: *field,
                });
            }
        }
        owned.sort_unstable();
    }

    fn parent_place(
        &self,
        file: &SyntaxFile<'_>,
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
