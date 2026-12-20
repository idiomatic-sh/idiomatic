//! Types for load-wide literal interning and relation remapping.

use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use rustc_hash::FxHashMap;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::description::types::RelationName;

/// Key identifying a relation declaration across packs of a single load.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelationKey {
    /// Relation name as written.
    pub name: RelationName,
    /// Provenance of the relation.
    pub source: RelationSource,
}

/// Load-wide deduplicated list of plan relations.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanRelations(pub Vec<PlanRelation>);

/// Deduplication index mapping a load-wide [`RelationKey`] to its [`RelationInput`] ordinal.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelationIndexMap(pub FxHashMap<RelationKey, RelationInput>);
