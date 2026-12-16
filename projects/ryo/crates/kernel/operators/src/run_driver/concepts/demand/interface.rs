//! Recursive demand through the selected producer driver.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use ryo_table::table::types::CellWord;

/// Execute producer requests against the bound frame and file.
pub trait DemandServicePort {
    /// Evaluate the requested node on this file.
    ///
    /// # Errors
    /// Propagates failures from the requested operation or any producer it demands.
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault>;
    /// Evaluate an as-of selection without the excluded files, retaining the filtered output.
    ///
    /// # Errors
    /// Rejects non-as-of operations before modifying the active frame.
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault>;
    /// Check for an early stop before demanding producers.
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer;
}
