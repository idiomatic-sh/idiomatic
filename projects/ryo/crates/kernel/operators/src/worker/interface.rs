//! Worker components share the caller's recorder.
use crate::kernels::interface::KernelsServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::{prefix::interface::PrefixServicePort, snapshot::interface::SnapshotServicePort};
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

/// Matches the scalar selection type across the binder, evaluator and stop policy.
/// This type check cannot establish that two instances share a configuration. The
/// composition root is responsible for supplying clones of one configured selection.
///
/// ```compile_fail,E0271
/// use instrumentation::Off;
/// use ryo_operators::kernels::interface::KernelsServicePort;
/// use ryo_operators::{compare::types::FunctionItems, worker::interface::ScalarFamily};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct OtherSelection;
/// fn mismatched<Store: WorkerTablesServicePort, K: KernelsServicePort<Store> + ScalarFamily<Selection = OtherSelection>>(kernels: K,prefix:impl ryo_operators::prefix::interface::PrefixServicePort) {
///     let stops = ryo_operators::stops::factory::new::<Store, _, _, _>(FunctionItems,prefix, Off);
///     let _ = ryo_operators::run::concepts::run_driver::factory::new::<Store,_,_,_,_>(
///         kernels, stops, ryo_operators::run::concepts::evaluate::factory::new(Off), Off,
///     );
/// }
/// ```
pub trait ScalarFamily {
    /// The selection type determined by the composition root.
    type Selection;
}
