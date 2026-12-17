//! Verify the same relation is visible to both startup and runtime lookup.
use super::interface::CatalogSnapshotServicePort;
use super::types::CatalogView;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, EngineRelationKind};
use crate::scan::service_test;
use instrumentation::Off;
use ryo_relations::catalog::types::{NameRef, Relation, RelationLookup};
use ryo_table::table::types::CellKind;

/// Prepare a complete test scan snapshot from the standard catalog.
pub(crate) fn snapshot() -> CatalogSnapshot {
    super::factory::new(service_test::catalog(Off), Off).capture()
}

fn check(service: &impl CatalogSnapshotServicePort) {
    let snapshot = service.capture();
    let view = CatalogView::from((&snapshot, Relation::FilesystemFile));
    assert_eq!(view.engine_kind, Some(EngineRelationKind::File));
    assert_eq!(view.kinds, &[CellKind::File]);
    assert_eq!(
        service.relation_named(NameRef::from("filesystem.file")),
        RelationLookup::Found(Relation::FilesystemFile)
    );
}

#[test]
fn captures_filesystem_file() {
    check(&super::factory::new(service_test::catalog(Off), Off));
}
