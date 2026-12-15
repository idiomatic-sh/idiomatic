//! Dispatch for two-source selections.
use super::schema::{BandHandled, PairContext};
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{
    table::types::RowNumber, table_read::interface::TableReadServicePort as TableRead,
};

/// Evaluate a selection over two readers and emit accepted row pairs.
pub(crate) trait BandServicePort {
    /// Dispatch an eligible two-source select through sorted-band join or pushdown equijoin.
    fn run_pair<S, E>(
        &self,
        select: &Selection,
        args_probe: &ProbeMark,
        inputs: &[S],
        ctx: PairContext<'_, S::Cursor<'_>>,
        eval: &mut E,
        emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
    ) -> Result<BandHandled, OperatorFault>
    where
        S: TableRead,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>;
}
