//! Lend the caller-selected writer and dictionary without exposing the worker frame.
use super::interface::RelationFillServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::worker_write::interface::WorkerWriteServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Bind the provider's selected implementation to the worker's restricted write port.
///
/// A provider receives no frame lifecycle capability.
///
/// ```compile_fail,E0599
/// use ryo_operators::worker_write::interface::WorkerWriteServicePort;
/// fn reset(mut supplied: impl WorkerWriteServicePort) {
///     supplied.request_ended();
/// }
/// ```
///
/// The factory cannot lend the whole frame in place of the writer.
///
/// ```compile_fail,E0277,E0271
/// use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
/// use ryo_operators::run::types::FileBuffers;
/// use ryo_symbols::intern::types::Dictionary;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn replace<S: WorkerTablesServicePort>(
///     inputs: &mut impl PlanInputsServicePort<S>,
///     frame: &mut FileBuffers<S>,
///     symbols: &mut Dictionary,
/// ) {
///     let _ = ryo_operators::relation_fill::factory::new::<S, _, _>(inputs, frame, symbols);
/// }
/// ```
pub fn new<'a, S, P, W>(
    provider: &'a mut P,
    writer: W,
    dictionary: &'a mut Dictionary,
) -> impl RelationFillServicePort + 'a
where
    S: WorkerTablesServicePort,
    P: PlanInputsServicePort<S>,
    W: WorkerWriteServicePort<Store = S> + 'a,
{
    P::Fill::from((provider, writer, dictionary))
}
