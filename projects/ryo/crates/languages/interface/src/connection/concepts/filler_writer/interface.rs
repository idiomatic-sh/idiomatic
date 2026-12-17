//! Stream one relation into a column sink.
use super::types::FillResult;
use crate::connection::types::{Fill, PartialRows};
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
pub trait FillerWriterServicePort
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// The item that determines both the row and its storage width.
    type Relation: RelationsItem;
    /// Source of this batch.
    type Producer: ProducerServicePort<Self::Relation>;
    /// Writer scoped to this batch of column spares.
    type Writer<'a, Push>: RowsServicePort<<Self::Relation as RelationsItem>::Row>
        + From<(Push, &'a mut Option<PartialRows>)>
    where
        Push: FnMut(<Self::Relation as RelationsItem>::Row);
    /// Publish a completed batch, preserving its first partial report.
    fn run(self) -> FillResult;
}
