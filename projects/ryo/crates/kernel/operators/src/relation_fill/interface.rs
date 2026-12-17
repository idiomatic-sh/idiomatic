//! Demand one relation without transferring worker ownership.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::Demand;
use crate::steps::types::RelationInput;

/// A provider bound to the current dictionary and table writer for the duration of one fill.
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
/// A provider cannot borrow the whole frame in place of the writer.
///
/// ```compile_fail,E0277
/// use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
/// use ryo_operators::run::types::FileBuffers;
/// use ryo_symbols::intern::types::Dictionary;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn replace<S: WorkerTablesServicePort, P: PlanInputsServicePort<S>>(
///     inputs: &mut P,
///     frame: &mut FileBuffers<S>,
///     symbols: &mut Dictionary,
/// ) {
///     let _ = P::Fill::from((inputs, frame, symbols));
/// }
/// ```
///
/// A valid write loan for another store cannot replace this provider’s writer.
///
/// ```compile_fail,E0271
/// use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
/// use ryo_operators::worker_write::interface::WorkerWriteServicePort;
/// use ryo_symbols::intern::types::Dictionary;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn replace<S, T, P, W>(inputs: &mut P, writes: W, symbols: &mut Dictionary)
/// where
///     S: WorkerTablesServicePort,
///     T: WorkerTablesServicePort,
///     P: PlanInputsServicePort<S>,
///     W: WorkerWriteServicePort<Store = T>,
/// {
///     let _ = P::Fill::from((inputs, writes, symbols));
/// }
/// ```
pub trait RelationFillServicePort {
    /// Populate the requested rows or return the provider's original fault.
    ///
    /// # Errors
    /// Returns the refusal when the requested facts are unavailable.
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault>;
}
