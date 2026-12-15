//! Resolve partitioned subgraphs in a prepared program.
use crate::prepare::types::PreparedProgram;

/// Analyze partition boundaries once for the whole plan.
pub(crate) trait SubgraphServicePort {
    /// Precompute static closed partition-keyed subgraph entries once at `prepare` time for every
    /// two-source `Select` equijoin partner and `Antijoin` right producer in `program`.
    /// Publish the entries and mark all nodes reachable by a heavy probe.
    fn precompute_partition_subgraphs(&self, program: &mut PreparedProgram);
}
