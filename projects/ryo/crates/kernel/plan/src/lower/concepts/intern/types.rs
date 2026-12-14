//! Types for load-wide literal interning and relation remapping.

use crate::lower::types::RelationSource;
use ryo_relations::description::types::RelationName;

/// Key identifying a relation declaration across packs of a single load.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RelationKey {
    /// Relation name as written.
    pub name: RelationName,
    /// Provenance of the relation.
    pub source: RelationSource,
}
