//! Operations that evaluate a prepared syntax prefix.

use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PlanNodeId;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run::types::TableHandle;
use ryo_table::Tables;
/// Dispatch direct materialization for the active prefix.
pub(crate) trait PrefixExecution {
    /// Lazily materialize `node` from `PrefixScratch` on first demand inside `evaluate_demanded!`.
    fn try_materialize<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables;
}
