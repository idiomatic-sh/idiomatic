//! File-anchoring rules and base relation scope checks for rule partitioning.

use crate::expansion::types::Steps;
use ryo_relations::catalog::types::Relation;

/// File-anchoring rules and base relation scope checks for rule partitioning.
pub(crate) trait AnchorsServicePort: Send + Sync {
    /// Collect distinct project-scoped catalog relations in step encounter order.
    fn project_catalog_relations(&self, steps: &Steps) -> Vec<Relation>;
}
