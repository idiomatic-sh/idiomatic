//! Build exactly the graph selected by the caller.
use super::interface::WorkerServicePort;
use crate::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, snapshot, step_snapshot};
use crate::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union,
};
use crate::{SnapshotServicePort, prefix::interface::PrefixServicePort};
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Construction inputs owned until the chosen graph consumes them.
pub(super) struct WorkerService<D> {
    /// Recorder and dependencies selected by the caller.
    inputs: D,
}

impl<D> WorkerService<D> {
    /// Capture the inputs once.
    pub(super) const fn new(inputs: D) -> Self {
        Self { inputs }
    }
}

impl<D> WorkerServicePort<D> for WorkerService<D> {
    fn snapshots<I>(self) -> impl SnapshotServicePort + Clone + Send + Sync
    where
        I: Instruments,
        D: Into<(I,)>,
    {
        let (instruments,) = self.inputs.into();
        let steps = step_snapshot::factory::new(instruments.clone());
        let patterns = prefix_pattern_snapshot::factory::new(instruments.clone());
        let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, instruments.clone());
        snapshot::factory::new(steps, prefixes, instruments)
    }

    fn prefix<I, L>(self) -> impl PrefixServicePort
    where
        I: Instruments,
        L: TreeLookupServicePort,
        D: Into<(I, L)>,
    {
        let (kit, lookup) = self.inputs.into();
        let pass = prefix_match::factory::new(kit.clone(), lookup);
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let patterns = prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
        let scan = prefix_eval::factory::new(kit.clone(), pass.clone(), patterns.clone());
        let tables = prefix_materialize::factory::new(kit.clone(), pass, patterns.clone());
        let unions = prefix_union::factory::new(kit.clone(), patterns.clone(), tables.clone());
        crate::prefix::factory::new(kit, scan, patterns, tables, unions)
    }
}
