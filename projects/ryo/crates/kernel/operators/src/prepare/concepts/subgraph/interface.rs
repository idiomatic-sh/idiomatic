//! Resolve partitioned subgraphs in a prepared program.
use crate::prepare::types::{PartitionTarget, PreparedProgram, StaticPartitionEntry};

/// Analyze partition boundaries once for the whole plan.
pub(in crate::prepare) trait SubgraphServicePort {
    /// Precompute static closed partition-keyed subgraph entries once at `prepare` time for every
    /// two-source `Select` equijoin partner and `Antijoin` right producer in `program`.
    fn precompute_partition_subgraphs(
        &self,
        program: &PreparedProgram,
    ) -> rustc_hash::FxHashMap<PartitionTarget, StaticPartitionEntry>;
}
