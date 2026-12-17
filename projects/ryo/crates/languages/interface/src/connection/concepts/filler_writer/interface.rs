//! Stream one relation into a column sink.
use super::types::FillResult;
use crate::connection::types::Fill;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort;
use ryo_relations::terms::types::AbsenceCause;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;

/// Select the typed producer before borrowing columns.
pub trait ProducerServicePort<R: RelationsItem>: Sized
where
    CatalogMembership: From<[R; 0]>,
{
    /// Bind the writer selected by the column owner.
    type Session<'a, T>: From<(Self, &'a mut T)> + EmitServicePort
    where
        T: RowsServicePort<R::Row> + 'a;
}

/// Write one relation for the selected file.
pub trait EmitServicePort {
    /// Return the extent or refusal from the language.
    fn emit(self) -> Fill;
}

/// Bind a typed batch to the selected column policy.
pub trait FillerWriterServicePort {
    /// Open a writer with the table borrowed for this batch.
    type Batch<'a, R, F, P>: From<(&'a Self, &'a mut F, P)>
        + BatchServicePort<Relation = R, Producer = P>
    where
        Self: 'a,
        R: RelationsItem + 'a,
        F: TableFill + ?Sized + 'a,
        P: ProducerServicePort<R> + 'a,
        CatalogMembership: From<[R; 0]>;
    /// Report a rejected request without publishing any columns.
    fn refused(&self, cause: AbsenceCause) -> FillResult;
}

/// Lazily take spares and publish them only for an accepted fill.
pub trait BatchServicePort
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// The item that determines both the row and its storage width.
    type Relation: RelationsItem;
    /// Source of this batch.
    type Producer: ProducerServicePort<Self::Relation>;
    /// Publish a completed batch, preserving its first partial report.
    fn run<const WIDTH: usize>(self) -> FillResult;
}
