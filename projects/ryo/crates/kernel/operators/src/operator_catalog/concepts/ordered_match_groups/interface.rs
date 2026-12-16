//! Pair ordered rows from shaped sources.
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operands::types::OutputColumn;
use crate::operator_catalog::collections::operators::ordered_match::types::{Input, Pairing};
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::{
    table::types::{CellWord, RowNumber},
    table_columns::interface::TableColumnsServicePort as TableColumns,
};

/// Pair either the next unused row or the nearest point on an ordered timeline.
pub trait OrderedMatchGroupsServicePort {
    /// Join paired inputs in original group order and project the written output columns.
    ///
    /// # Errors
    /// Returns a schema or ordering fault if the input groups cannot be paired.
    fn pair_rows<Rows>(
        &self,
        left: &Input<'_, Rows>,
        right: &Input<'_, Rows>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: Option<&[CellWord]>,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns;
    /// Consume matching inputs in key and order sequence using the cursors shared with projection.
    ///
    /// # Errors
    /// Returns a fault for incompatible keys or duplicate ordering values.
    fn consume_inputs<'a, Rows>(
        &self,
        left: &Input<'a, Rows>,
        right: &Input<'a, Rows>,
        left_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
        right_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
        dictionary: &Dictionary,
        emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns;
}
