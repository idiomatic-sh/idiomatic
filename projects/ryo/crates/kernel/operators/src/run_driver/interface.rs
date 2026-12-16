//! Execute a producer in the calling node's frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::types::FileBuffers;
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;
/// Recursively evaluate producers with the execution’s existing frame.
pub trait RunDriverServicePort<S: WorkerTablesServicePort>: Sync {
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Scoped demand with the same borrowed worker frame used by the enclosing evaluation.
    type Demand<'a, P, R>: FileRunServicePort<Table = S::Table>
        + From<(&'a Self, &'a mut FileBuffers<S>, &'a mut P, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// Internal execution protocol. Only the driver may bypass the initial cache check.
pub(super) trait DemandSteps<Store: WorkerTablesServicePort> {
    /// Measure one demand, including cache hits and errors.
    fn demand(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded: Option<&[CellWord]>,
    ) -> Result<(), OperatorFault>;
    /// Resolve a node that was absent from the frame.
    fn compute(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded: Option<&[CellWord]>,
    ) -> Result<(), OperatorFault>;
    /// Open the input that determines whether a physical step is needed.
    fn gate<'t>(
        &mut self,
        program: &PreparedProgram,
        producer: PlanNodeId,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<Option<Store::Reader<'t>>, OperatorFault>
    where
        Store: 't;
    /// Execute one admitted physical step.
    fn execute(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        bound: &BoundNode,
        lifetime: StepScope,
        excluded: Option<&[CellWord]>,
    ) -> Result<(), OperatorFault>;
    /// Release unprotected producer rows after the final reader has dropped.
    fn release_single_consumers(&mut self, program: &PreparedProgram, node: PlanNodeId);
}
