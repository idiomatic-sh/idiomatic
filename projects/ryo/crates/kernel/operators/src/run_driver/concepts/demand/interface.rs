//! The `demand` contract.
use super::types::GateReader;
use crate::operator_catalog::collections::operators::ordered_match::types::FileScope;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;

/// Internal execution protocol. Only the driver may bypass the initial cache check.
pub(in crate::run_driver) trait DemandServicePort<Store: WorkerTablesServicePort> {
    /// Measure one demand, including cache hits and errors.
    fn demand(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault>;
    /// Resolve a node that was absent from the frame.
    fn compute(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault>;
    /// Open the input that determines whether a physical step is needed.
    fn gate<'t>(
        &mut self,
        program: &PreparedProgram,
        producer: PlanNodeId,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<GateReader<Store::Reader<'t>>, OperatorFault>
    where
        Store: 't;
    /// Execute one admitted physical step.
    fn execute_bound_node(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        bound: &BoundNode,
        lifetime: StepScope,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault>;
    /// Release unprotected producer rows after the final reader has dropped.
    fn release_single_consumers(&mut self, program: &PreparedProgram, node: PlanNodeId);
}
