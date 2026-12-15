//! Select one constructor per request and inspect its returned production graph.
use super::interface::WorkerServicePort;
use crate::prefix::interface::PrefixServicePort as _;
use crate::{
    prepare::concepts::snapshot::interface::SnapshotServicePort as _,
    prepare::concepts::snapshot::types::EmissionModeSnapshot,
    prepare::concepts::snapshot::types::PreparedSnapshot, prepare::types::PreparedProgram,
};
use instrumentation::Off;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use std::cell::Cell;

#[test]
fn each_selection_builds_only_the_requested_graph() {
    let tree = crate::builder::empty_tree();
    let calls = Cell::new((0_usize, 0_usize));
    let codec = |kit| {
        let (codecs, prefixes) = calls.get();
        calls.set((codecs + 1, prefixes));
        crate::builder::worker(kit, tree.lookup().clone()).snapshots()
    };
    let prefix = |kit| {
        let (codecs, prefixes) = calls.get();
        calls.set((codecs, prefixes + 1));
        crate::builder::worker(kit, tree.lookup().clone()).prefix()
    };
    check(
        super::factory::new(Off, codec, prefix),
        super::factory::new(Off, codec, prefix),
    );
    assert_eq!(calls.get(), (1, 1));
}

/// Independent wire image of a fresh ad hoc plan.
#[derive(Debug)]
struct EmptyPlan;

impl PartialEq<EmptyPlan> for PreparedSnapshot {
    fn eq(&self, _: &EmptyPlan) -> bool {
        self.shapes.is_empty()
            && self.regexes.is_empty()
            && self.globs.is_empty()
            && self.calls.is_empty()
            && self.symbol_sets.is_empty()
            && self.nodes.is_empty()
            && self.demands.is_empty()
            && self.rule_demands.is_empty()
            && self.refused.is_empty()
            && self.emission == EmissionModeSnapshot::AdHoc
            && self.partition_subgraphs.is_empty()
            && self.prefix.prefix_fingerprint.0 == 0
            && self.prefix.kind_words.is_empty()
            && self.prefix.byte_predicates.is_empty()
            && self.prefix.const_texts.is_empty()
            && self.prefix.matchers.is_empty()
            && self.prefix.node_bindings.is_empty()
            && self.prefix.node_matchers.is_empty()
    }
}

fn check(codec: impl WorkerServicePort, worker: impl WorkerServicePort) {
    let empty = PreparedProgram::default();
    assert_eq!(codec.snapshots().snapshot_prepared(&empty), EmptyPlan);
    assert_eq!(worker.prefix().has_matchers(&empty), Presence::Absent);
}
