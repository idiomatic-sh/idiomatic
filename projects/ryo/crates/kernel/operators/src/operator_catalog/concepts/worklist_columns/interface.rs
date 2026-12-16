//! Open the two worklist relations, sharing cursors between aliased fields.
use super::schema::WorklistColumns;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Prepare the projection and the edge ordering from a paired column session.
pub(crate) trait WorklistColumnsServicePort<'scan>: ColumnsServicePort<'scan, 0> {
    /// Bind the source and transition columns once each.
    fn bind_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        root_keys: &[ColumnNumber],
        edge_keys: &[ColumnNumber],
    ) -> Result<WorklistColumns<'scan, Self::Left, Self::Right>, OperatorFault>;
}
