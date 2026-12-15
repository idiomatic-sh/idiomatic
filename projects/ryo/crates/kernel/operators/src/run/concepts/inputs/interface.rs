//! Resolve one physical source through the installed worker.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Resolve inputs before any upstream work or relation fill.
pub trait InputsServicePort {
    /// Resolve an input ordinal as far as possible without invoking `Run::run` or instrumented fills.
    ///
    /// # Errors
    /// Returns the original resolution fault if the requested source is unavailable.
    fn resolve_input<'p, 't, D, S, P, R>(
        &self,
        run: &mut Evaluation<'p, D, S, P, R>,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<ResolvedInput<'p, S::Reader<'t>>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
