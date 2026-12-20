//! Relation numbering contract shared by cache keys and persisted programs.

use crate::domain::pack_cache::types::PackRelationLookup;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;

/// Relation numbering shared by cache keys and persisted programs.
/// Each ordinal must fit in the pack format's 16-bit field and resolve back to its relation.
pub(crate) trait PackRelationsServicePort: Send + Sync {
    /// Return the stable wire ordinal of this catalog relation.
    fn ordinal(&self, relation: Relation) -> Count;

    /// Resolve an ordinal or reject a value outside this catalog.
    fn relation_at(&self, ordinal: Count) -> PackRelationLookup;
}

impl<C: CatalogServicePort + Send + Sync> PackRelationsServicePort for C {
    fn ordinal(&self, relation: Relation) -> Count {
        self.number_of(relation)
    }

    fn relation_at(&self, ordinal: Count) -> PackRelationLookup {
        PackRelationLookup::from(self.all().get(usize::from(ordinal)).copied())
    }
}
