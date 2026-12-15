//! Type compatibility between the selected worker components.
/// Matches the scalar selection type across the binder, evaluator and stop policy.
/// This type check cannot establish that two instances share a configuration. The
/// composition root is responsible for supplying clones of one configured selection.
///
/// ```compile_fail,E0271
/// use instrumentation::Off;
/// use ryo_operators::kernels::interface::KernelsServicePort;
/// use ryo_operators::{compare::types::FunctionItems, worker::types::ScalarFamily};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct OtherSelection;
/// fn mismatched<Store: WorkerTablesServicePort, K: KernelsServicePort<Store> + ScalarFamily<Selection = OtherSelection>>(kernels: K,prefix:impl ryo_operators::prefix::interface::PrefixServicePort) {
///     let stops = ryo_operators::stops::factory::new::<Store, _, _, _>(FunctionItems,prefix, Off);
///     let _ = ryo_operators::run_driver::factory::new::<Store,_,_,_,_>(
///         kernels, stops, ryo_operators::run::concepts::evaluate::factory::new(Off), Off,
///     );
/// }
/// ```
pub trait ScalarFamily {
    /// The selection type determined by the composition root.
    type Selection;
}
