//! Pair ordered rows from shaped sources.

use crate::operator_catalog::collections::operators::ordered_match::types::{
    BoundInput, Input, Pairing,
};
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::semantic_ordering::interface::SemanticOrdering;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellWord, RowNumber, TableColumns};

/// Pair either the next unused row or the nearest point on an ordered timeline.
pub(crate) trait OrderedPairing {
    /// Join paired inputs in original group order and project the written output columns.
    fn pair_rows<Rows>(
        &self,
        left: &Input<'_, Rows>,
        right: &Input<'_, Rows>,
        output: &[OutputColumn],
        pairing: Pairing<'_, impl instrumentation::Instruments>,
        excluded: Option<&[CellWord]>,
        writer: &mut impl RowWrite,
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns;
    /// Consume matching inputs in key and order sequence using the cursors shared with projection.
    fn consume_inputs<'a, Rows>(
        &self,
        left: &mut BoundInput<'a, Rows>,
        right: &mut BoundInput<'a, Rows>,
        dictionary: &impl SemanticOrdering,
        emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns;
}
