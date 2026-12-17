//! Stream one relation into a column sink.
use super::types::FillResult;
use crate::connection::types::Fill;
use crate::connection::types::PartialRows;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort;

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

/// Lazily take spares and return each one to the table owner.
pub trait FillerWriterServicePort<R: RelationsItem>
where
    CatalogMembership: From<[R; 0]>,
{
    /// Source of this batch.
    type Producer: ProducerServicePort<R>;
    /// Short-lived writer backed by the current store spares.
    type Writer<'a, P>: RowsServicePort<R::Row> + From<(P, &'a mut Option<PartialRows>)>
    where
        P: FnMut(R::Row);
    /// Publish a completed batch, preserving its first partial report.
    fn run(self) -> FillResult;
}
