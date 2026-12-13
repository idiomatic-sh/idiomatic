//! Canonical candidate ordering.

use super::interface::CandidateInventory as _;
use crate::author::types::FilePath;

#[test]
fn candidate_inventory_removes_nonadjacent_repeats_without_collapsing_distinct_paths() {
    let path = |text: &str| FilePath::from(text.to_owned());
    let mut candidates = crate::author::types::ProjectEntries(vec![
        path("b/x"),
        path("a/x"),
        path("b/x"),
        path("a/X"),
    ]);
    let before = candidates.0.as_ptr();
    super::service::CandidateInventoryService::new(instrumentation::Off).normalize(&mut candidates);
    assert_eq!(candidates.0, [path("a/X"), path("a/x"), path("b/x")]);
    assert_eq!(before, candidates.0.as_ptr());
}
