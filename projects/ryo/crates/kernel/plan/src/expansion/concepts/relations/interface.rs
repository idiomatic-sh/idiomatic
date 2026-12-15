//! Relation lowering: context table calls, declared/bound descriptions, and interning.
use crate::expansion::concepts::state::types::{PackExpander, RelationKeyRef, ResolvedRelation};
use crate::expansion::types::ExpandedFailure;
use ryo_relations::catalog::types::Relation;

/// Relation lowering: context table calls, declared/bound descriptions, and interning.
pub(crate) trait RelationsServicePort: Send + Sync {
    /// Return the catalog's file inventory if available.
    fn file_inventory(&self) -> Option<Relation>;
    /// Resolve a relation name against catalog, declared, hosted, or bound observations.
    fn resolve_relation(
        &self,
        expander: &mut PackExpander<'_>,
        name: RelationKeyRef<'_>,
    ) -> Result<ResolvedRelation, ExpandedFailure>;
}
