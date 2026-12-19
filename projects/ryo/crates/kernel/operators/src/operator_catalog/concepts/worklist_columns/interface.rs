//! Open the two worklist relations, sharing cursors between aliased fields.
use super::schema::WorklistColumns;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Root and edge projections retain independent cursor and key storage types.
type WorklistFields<'scan, S> =
    WorklistColumns<
        <<<S as WorklistColumnsSessionServicePort<'scan>>::Pair as PairedColumnsServicePort<
            'scan,
            0,
        >>::Left as TableColumns>::Cursor<'scan>,
        <<<S as WorklistColumnsSessionServicePort<'scan>>::Pair as PairedColumnsServicePort<
            'scan,
            0,
        >>::Right as TableColumns>::Cursor<'scan>,
        <S as WorklistColumnsSessionServicePort<'scan>>::RootKeys,
        <S as WorklistColumnsSessionServicePort<'scan>>::EdgeKeys,
    >;
/// Prepare the projection and the edge ordering from a paired column session.
pub trait WorklistColumnsSessionServicePort<'scan> {
    /// The active paired readers and output sink.
    type Pair: PairedColumnsServicePort<'scan, 0>;
    /// Root prefix in the order supplied by the declaration.
    type RootKeys: AsRef<
        [<<Self::Pair as PairedColumnsServicePort<'scan, 0>>::Left as TableColumns>::Cursor<
            'scan,
        >],
    >;
    /// Transition prefix in the order supplied by the declaration.
    type EdgeKeys: AsRef<
        [<<Self::Pair as PairedColumnsServicePort<'scan, 0>>::Right as TableColumns>::Cursor<
            'scan,
        >],
    >;
    /// Use the same physical pair before and after lazy field binding.
    fn pair(&mut self) -> &mut Self::Pair;
    /// Bind the source and transition columns once each.
    ///
    /// # Errors
    /// Reject a missing or incompatible root or transition field.
    fn bind_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        root_keys: &[ColumnNumber],
        edge_keys: &[ColumnNumber],
    ) -> Result<WorklistFields<'scan, Self>, OperatorFault>;
}

/// Select field binding once for all worklist scans on this worker.
pub trait WorklistColumnsServicePort: Clone + Send + Sync {
    /// Shared worker selection retained across scans.
    type Policy;
    /// Borrow the configured policy for one scan.
    fn columns_policy(&self) -> &Self::Policy;
    /// A session borrows only this worker's resources for the current step.
    type Session<'a, C: PairedColumnsServicePort<'a, 0> + 'a>: WorklistColumnsSessionServicePort<'a, Pair = C>
        + From<(&'a Self::Policy, C)>
        + 'a
    where
        Self: 'a;
}
