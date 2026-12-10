//! Unit tests for `CatalogSnapshot` and `FileDemand` defaults.

use super::types::FileDemand;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use ryo_relations::{Catalog as _, CatalogService};
use ryo_tree::Presence;

#[test]
fn catalog_snapshot_captures_all_relations_and_syntax_tree() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    assert_eq!(snapshot.all.len(), CatalogService.all().len());
    assert!(snapshot.syntax_tree.is_some());
    assert_eq!(FileDemand::default().has_plan, Presence::Absent);
}
