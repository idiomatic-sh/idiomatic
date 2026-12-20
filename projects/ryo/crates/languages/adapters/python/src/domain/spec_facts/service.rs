//! The `spec_facts` service: queries over the interpolations of a walked file. An interpolation belongs to the f-string
//! that holds it, through any format spec it stands in; the interpolations of one f-string are numbered in the order they are
//! written, and one that stands in the format spec of another has that one for its parent.
use super::interface::SpecFactsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::spec_facts::types::{
    OwnedField, OwnedFields, ParentSpecPlace, SpecOrdinal, SpecOwner,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// The `spec_facts` concept's implementation.
#[derive(Debug)]
pub(super) struct SpecFactsService<I, G> {
    /// The kit selected by the worker.
    instruments: I,
    /// Selected field index.
    nodes: G,
}

impl<I: Instruments, G: NodeIndexServicePort> SpecFactsService<I, G> {
    /// Bind the worker kit without copying it into any field record.
    pub(super) const fn new(nodes: G, instruments: I) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: Instruments, G: NodeIndexServicePort> SpecFactsServicePort for SpecFactsService<I, G> {
    fn owner(&self, file: &SyntaxFile<'_>, at: Position) -> SpecOwner {
        let mut below = at;
        let mut above = Element::from((file.table, at)).parent;
        while above != below {
            if syntax_types::kind_of(Element::from((file.table, above)).kind)
                == Kind::Node(Node::JoinedStr)
                && Element::from((file.table, above)).field
                    != self.nodes.field_code(Field::FormatSpec)
            {
                return SpecOwner::Owned(above);
            }
            below = above;
            above = Element::from((file.table, above)).parent;
        }
        SpecOwner::Outside
    }

    fn owned_fields(&self, file: &SyntaxFile<'_>, owned: &mut OwnedFields) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SpecFactsService.owned_fields)
        )));
        owned.clear();
        for field in &file.table[syntax_types::kind_bits(Kind::Node(Node::FormattedValue))] {
            if let SpecOwner::Owned(owner) = self.owner(file, *field) {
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
    ) -> ParentSpecPlace {
        let mut above = Element::from((file.table, field.field)).parent;
        loop {
            if above == field.owner {
                return ParentSpecPlace::TopLevel;
            }
            if let Some(found) = group.iter().position(|each| each.field == above) {
                return ParentSpecPlace::Nested(SpecOrdinal(found));
            }
            let next = Element::from((file.table, above)).parent;
            if next == above {
                return ParentSpecPlace::TopLevel;
            }
            above = next;
        }
    }
}
