//! Unit tests for `CatalogSnapshot`.

use super::types::CatalogSnapshot;
use ryo_relations::{Catalog as _, CatalogService};

#[test]
fn catalog_snapshot_captures_all_relations_and_syntax_tree() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    assert_eq!(snapshot.all.len(), CatalogService.all().len());
    assert!(snapshot.syntax_tree.is_some());
}
