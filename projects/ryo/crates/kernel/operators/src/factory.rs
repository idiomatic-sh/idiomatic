//! Compose the prepared plan format and its shared value pools.

use crate::prefix::interface::{PrefixBindingsServicePort, PrefixServicePort};
use crate::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, snapshot, step_snapshot};
use crate::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union,
};
use crate::{PreparedProgram, PreparedRestoreFault, PreparedSnapshot, SnapshotServicePort};

/// Bind both directions of the prepared plan format to the caller's recorder.
/// The graph and prefix codecs share the same step and pool conversion policy.
#[must_use = "use the configured plan codec to snapshot or restore a program"]
pub fn new<I>(
    instruments: I,
) -> impl SnapshotServicePort + PrefixBindingsServicePort + Clone + Send + Sync
where
    I: instrumentation::Instruments,
{
    let steps = step_snapshot::factory::new(instruments.clone());
    let patterns = prefix_pattern_snapshot::factory::new(instruments.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, instruments.clone());
    Operators {
        snapshots: snapshot::factory::new(steps, prefixes, instruments.clone()),
        instruments,
    }
}

/// The prepared plan codec and the worker recorder used to bind its syntax passes.
#[derive(Clone)]
struct Operators<I, S> {
    /// Recorder selected by the caller.
    instruments: I,
    /// Prepared plan encoder and decoder.
    snapshots: S,
}
impl<I, S: SnapshotServicePort> SnapshotServicePort for Operators<I, S> {
    fn snapshot_prepared(&self, program: &PreparedProgram) -> PreparedSnapshot {
        self.snapshots.snapshot_prepared(program)
    }
    fn restore_prepared(
        &self,
        snapshot: PreparedSnapshot,
    ) -> Result<PreparedProgram, PreparedRestoreFault> {
        self.snapshots.restore_prepared(snapshot)
    }
}
impl<I: instrumentation::Instruments, S> PrefixBindingsServicePort for Operators<I, S> {
    fn prefix(
        self,
        lookup: impl ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    ) -> impl PrefixServicePort {
        let kit = self.instruments;
        let pass = prefix_match::factory::new(kit.clone(), lookup);
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let patterns = prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
        let scan = prefix_eval::factory::new(kit.clone(), pass.clone(), patterns.clone());
        let tables = prefix_materialize::factory::new(kit.clone(), pass, patterns.clone());
        let unions = prefix_union::factory::new(kit.clone(), patterns.clone(), tables.clone());
        crate::prefix::factory::new(kit, scan, patterns, tables, unions)
    }
}
