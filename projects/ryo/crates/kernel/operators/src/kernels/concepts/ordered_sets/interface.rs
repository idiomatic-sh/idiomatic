//! Ordered-pair and set operations over materialized inputs.
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Run literal row emission against the current row store.
pub trait OrderedSetsServicePort<'scope, 'frame, S: Tables> {
    /// Write the rows encoded in the shared literal recipe.
    ///
    /// # Errors
    /// Returns a fault if the recipe contains no literal rows or the output slot is unavailable.
    fn rows(&mut self, step: &PreparedStep) -> Result<(), OperatorFault>;
}
