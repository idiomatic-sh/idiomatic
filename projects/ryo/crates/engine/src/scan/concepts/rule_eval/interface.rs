//! A node execution bound to the current rule, file and worker.

use super::types::{LocalEmitRequest, MaterializedCut};
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use crate::scan::errors::FileRefusal;
use ryo_operators::PlanNodeId;
use ryo_table::Tables;

/// Run one node while its worker buffers are exclusively borrowed.
pub(crate) trait RuleEvalServicePort<S: Tables> {
    /// Materialize an intermediate crossing and extend partial reads from lazy fills.
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Option<MaterializedCut<S::Table>>, FileRefusal>;

    /// Publish the current rule's local result while the operator frame is live.
    fn evaluate_local_emit(
        self,
        request: LocalEmitRequest<'_>,
    ) -> Result<RuleAnswer<S>, FileRefusal>;
}
