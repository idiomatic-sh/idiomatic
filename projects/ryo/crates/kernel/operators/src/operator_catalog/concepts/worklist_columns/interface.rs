//! Open the two worklist relations, sharing cursors between aliased fields.
use super::schema::WorklistColumns;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Projection retaining both physical cursor types of the selected pair.
type WorklistFields<'scan, C> = WorklistColumns<
    'scan,
    <C as ColumnsServicePort<'scan, 0>>::Left,
    <C as ColumnsServicePort<'scan, 0>>::Right,
>;

/// Prepare the projection and the edge ordering from a paired column session.
pub(crate) trait WorklistColumnsServicePort<'scan> {
    /// The active paired readers and output sink.
    type Pair: ColumnsServicePort<'scan, 0>;
    /// Use the same physical pair before and after lazy field binding.
    fn pair(&mut self) -> &mut Self::Pair;
    /// Bind the source and transition columns once each.
    fn bind_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        root_keys: &[ColumnNumber],
        edge_keys: &[ColumnNumber],
    ) -> Result<WorklistFields<'scan, Self::Pair>, OperatorFault>;
}
