//! Unit tests for `CatalogSnapshot` and `FileDemand` defaults.

use super::types::FileDemand;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use ryo_relations::{CatalogService, catalog::interface::Catalog as _};
use ryo_tree::tree_read::types::Presence;

#[test]
fn catalog_snapshot_captures_all_relations() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    assert_eq!(snapshot.all.len(), CatalogService.all().len());
    assert_eq!(FileDemand::default().has_plan, Presence::Absent);
}
