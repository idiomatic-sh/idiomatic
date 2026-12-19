//! Capture and look up the same selected relation vocabulary.
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use ryo_relations::catalog::types::{NameRef, RelationLookup};

/// The relation definitions used for startup and project relation lookup.
pub trait CatalogSnapshotServicePort {
    /// Freeze the worker metadata once per scan.
    fn capture(&self) -> CatalogSnapshot;
    /// Resolve the supplied wire name in this catalog.
    fn relation_named(&self, name: NameRef<'_>) -> RelationLookup;
}
