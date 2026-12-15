//! Persist bound steps with stable references to the shared value pools.
use super::types::PoolEncoder;
use super::types::RestoredPools;
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::prepare::concepts::prefix_snapshot::types::{GlobPoolId, RegexPoolId};
use crate::prepare::concepts::snapshot::types::BoundNodeSnapshot;
use crate::prepare::concepts::snapshot::types::{
    GlobPoolEntry, PatternString, PreparedRestoreFault,
};
use crate::prepare::types::BoundNode;

/// Extract a complete sequence of steps before encoding prefix matchers.
pub(crate) trait StepSnapshotServicePort {
    /// Preserve the execution order and pool references of each step.
    fn snapshot_nodes(
        &self,
        nodes: &[BoundNode],
        pools: &mut PoolEncoder,
    ) -> Vec<BoundNodeSnapshot>;

    /// Compile each distinct regular expression once.
    fn compile_regex(
        &self,
        pattern: &PatternString,
    ) -> Result<regex::bytes::Regex, PreparedRestoreFault>;
    /// Decode and check the shared compiled glob.
    fn compile_glob_entry(
        &self,
        entry: GlobPoolEntry,
    ) -> Result<TextGlobProgram, PreparedRestoreFault>;
    /// Reuse a regex across steps and prefixes.
    fn intern_regex(&self, pools: &mut PoolEncoder, pattern: PatternString) -> RegexPoolId;
    /// Reuse a glob across steps and prefixes.
    fn intern_glob(&self, pools: &mut PoolEncoder, program: &TextGlobProgram) -> GlobPoolId;
    /// Validate dependencies in topological order.
    fn restore_nodes(
        &self,
        nodes: Vec<BoundNodeSnapshot>,
        pools: &RestoredPools,
    ) -> Result<Vec<BoundNode>, PreparedRestoreFault>;
}
