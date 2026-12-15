//! Dispatch for two-source selections.
use super::schema::BandHandled;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;

/// Evaluate a selection on the two readers bound for this operation.
pub(crate) trait BandServicePort {
    /// Try a sorted band before using the equijoin or Cartesian fallback.
    fn run_pair(
        &mut self,
        select: &Selection,
        args_probe: &ProbeMark,
    ) -> Result<BandHandled, OperatorFault>;
}
