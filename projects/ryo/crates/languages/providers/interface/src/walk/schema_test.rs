//! Unit tests for the syntax-tree provider contract and telemetry probe harness.

use super::schema::WalkSuiteLabel;

mod capabilities;
mod contract;
mod probe;

#[test]
fn walk_contract_suite_labels_are_distinct() {
    let labels = [
        WalkSuiteLabel("capabilities"),
        WalkSuiteLabel("contract"),
        WalkSuiteLabel("probe"),
    ];
    assert_ne!(labels[0], labels[1]);
    assert_ne!(labels[1], labels[2]);
}
