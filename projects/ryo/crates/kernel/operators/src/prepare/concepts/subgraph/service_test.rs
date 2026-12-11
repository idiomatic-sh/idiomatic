//! Verify static closed partition-keyed subgraph precomputation at prepare time.
use super::service::{compute_static_partition_entry, precompute_partition_subgraphs};
use crate::prepare::types::PreparedProgram;

#[test]
fn empty_program_has_no_precomputed_partition_subgraphs() {
    let program = PreparedProgram::default();
    assert!(precompute_partition_subgraphs(&program).is_empty());
    assert!(compute_static_partition_entry(&program, 0.into(), 0.into()).is_none());
}
