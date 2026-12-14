//! Types for load-wide literal interning and relation remapping.

use crate::lower::types::RelationSource;
use rustc_hash::FxHashSet;
use ryo_operators::{SharedExpression, SharedItems, SharedRows};
use ryo_relations::description::types::RelationName;

/// Load-wide interning pools for shared literal rows, expressions, and select items.
#[derive(Default)]
pub(crate) struct SharedPlanData {
    /// Interned constant row tables.
    pub rows: FxHashSet<SharedRows>,
    /// Interned select predicates.
    pub conditions: FxHashSet<SharedExpression>,
    /// Interned select projection lists.
    pub projections: FxHashSet<SharedItems>,
}

/// Key identifying a relation declaration across packs of a single load.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RelationKey {
    /// Relation name as written.
    pub name: RelationName,
    /// Provenance of the relation.
    pub source: RelationSource,
}
