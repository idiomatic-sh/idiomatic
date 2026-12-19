//! The association between each provider's model and its typed row reader.
use crate::connection::concepts::fill_item::interface::FillItemServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort;

/// A provider item published behind its collection factory. Its worker owns
/// the policies and borrows one concrete destination for each row stream.
pub trait FillBindingServicePort: Sized
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation whose rows are written.
    type Relation: RelationsItem;
    /// Measurement policy fixed at construction.
    type Instruments: Instruments;
    /// Borrow the recording policy selected by this provider.
    fn instruments(&self) -> &Self::Instruments;
    /// Provider model shared by the worker's readers.
    type File<'f>;
    /// A reader bound to the selected destination, optionally narrowed by a key.
    type Reader<'a, Out, Selector>: From<(&'a Self, &'a mut Out, Selector)>
        + for<'f> FillItemServicePort<
            Provider = Self,
            Instruments = Self::Instruments,
            Relation = Self::Relation,
            File<'f> = Self::File<'f>,
        >
    where
        Self: 'a,
        Out: RowsServicePort<<Self::Relation as RelationsItem>::Row> + 'a;
}
