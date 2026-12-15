//! Persist bound steps with stable references to the shared value pools.
use super::types::{PoolEncoder, RestoredPools};
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::prepare::concepts::prefix_snapshot::types::{GlobPoolId, RegexPoolId};
use crate::prepare::concepts::snapshot::types::{
    BoundNodeSnapshot, GlobPoolEntry, PatternString, PreparedRestoreFault,
};
use crate::prepare::types::BoundNode;
use regex::bytes::Regex;

/// Extract a complete sequence of steps before encoding prefix matchers.
pub trait StepSnapshotServicePort {
    /// Preserve the execution order and pool references of each step.
    fn snapshot_nodes(
        &self,
        nodes: &[BoundNode],
        pools: &mut PoolEncoder,
    ) -> Vec<BoundNodeSnapshot>;

    /// Compile each distinct regular expression once.
    ///
    /// # Errors
    /// Returns a compilation error for an invalid regular expression.
    fn compile_regex(&self, pattern: &PatternString) -> Result<Regex, PreparedRestoreFault>;
    /// Decode and check the shared compiled glob.
    ///
    /// # Errors
    /// Rejects invalid patterns and out-of-range or misaligned glob bounds.
    fn compile_glob_entry(
        &self,
        entry: GlobPoolEntry,
    ) -> Result<TextGlobProgram, PreparedRestoreFault>;
    /// Reuse a regex across steps and prefixes.
    fn intern_regex(&self, pools: &mut PoolEncoder, pattern: PatternString) -> RegexPoolId;
    /// Reuse a glob across steps and prefixes.
    fn intern_glob(&self, pools: &mut PoolEncoder, program: &TextGlobProgram) -> GlobPoolId;
    /// Validate dependencies in topological order.
    ///
    /// # Errors
    /// Rejects invalid node references, pooled values or step metadata.
    fn restore_nodes(
        &self,
        nodes: Vec<BoundNodeSnapshot>,
        pools: &RestoredPools,
    ) -> Result<Vec<BoundNode>, PreparedRestoreFault>;
}
