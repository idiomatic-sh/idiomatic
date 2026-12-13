//! Pair ordered rows from shaped sources.
use crate::operator_catalog::concepts::columns::interface::ColumnCache;

use crate::operator_catalog::collections::operators::ordered_match::types::{Input, Pairing};
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::Dictionary;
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
    fn consume_inputs<'a, Rows, Cache>(
        &self,
        left: &Input<'a, Rows>,
        right: &Input<'a, Rows>,
        left_opened: &mut Cache,
        right_opened: &mut Cache,
        dictionary: &Dictionary<impl instrumentation::Instruments>,
        emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns,
        Cache: ColumnCache<Rows::Cursor<'a>>;
}
