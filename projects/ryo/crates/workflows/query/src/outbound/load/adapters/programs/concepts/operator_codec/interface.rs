//! Relation numbering used throughout one cache.
use ryo_relations::{Catalog, Relation};
use ryo_table::Count;
/// Relation numbering shared by cache keys and persisted programs.
/// Each ordinal must fit in the pack format's 16-bit field and resolve back to its relation.
pub(in crate::outbound::load) trait PackRelations {
    /// Return the stable wire ordinal of this catalog relation.
    fn ordinal(&self, relation: Relation) -> Count;
    /// Resolve an ordinal or reject a value outside this catalog.
    fn relation_at(&self, ordinal: Count) -> Option<Relation>;
}

impl<C: Catalog> PackRelations for C {
    fn ordinal(&self, relation: Relation) -> Count {
        self.number_of(relation)
    }

    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        self.all().get(usize::from(ordinal)).copied()
    }
}
