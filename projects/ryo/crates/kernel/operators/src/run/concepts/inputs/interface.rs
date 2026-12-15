//! Resolve one physical source through the installed worker.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::schema::ResolvedInput;
use crate::steps::types::PlanNodeId;
use crate::steps::types::SourceOrdinal;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Resolve inputs before any upstream work or relation fill.
pub(crate) trait InputResolution {
    /// Resolve an input ordinal as far as possible without invoking `Run::run` or instrumented fills.
    fn resolve_input<'p, 't, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'p, D, S, P, R>,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t std::cell::OnceCell<S::Table>,
    ) -> Result<ResolvedInput<'p, 't, S>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputs<S>,
        R: Resources<Instruments = P::Instruments>;
}
