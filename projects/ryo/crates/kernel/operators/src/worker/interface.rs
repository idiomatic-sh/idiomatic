//! Worker components share the caller's recorder.
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::{
    prefix::interface::PrefixServicePort,
    prepare::concepts::snapshot::interface::SnapshotServicePort,
};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Construct only the graph the caller will use.
pub trait WorkerServicePort {
    /// Bind both directions of the prepared plan format.
    fn snapshots(self) -> impl SnapshotServicePort + Clone + Send + Sync;

    /// Bind active scans, deferred probes and materialization to the same lookup.
    fn prefix(self) -> impl PrefixServicePort;

    /// Route one operator through its selected binder and executor.
    fn replace<Store, K, X>(
        &self,
        primary: K,
        name: OperatorName,
        replacement: X,
    ) -> impl KernelsServicePort<Store> + ScalarFamily<Selection = K::Selection> + use<Self, Store, K, X>
    where
        Store: WorkerTablesServicePort,
        K: KernelsServicePort<Store> + ScalarFamily,
        X: KernelsServicePort<Store> + ScalarFamily<Selection = K::Selection>;
}
