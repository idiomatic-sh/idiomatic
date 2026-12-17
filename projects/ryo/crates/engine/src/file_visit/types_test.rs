//! Unit tests for `CatalogSnapshot` and `FileDemand` defaults.

use super::types::FileDemand;
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_tree::tree_read::types::Presence;

#[test]
fn catalog_snapshot_captures_all_relations() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    assert_eq!(
        snapshot.all.len(),
        crate::scan::service_test::relations(Off).all().len()
    );
    assert_eq!(FileDemand::default().has_plan, Presence::Absent);
}
