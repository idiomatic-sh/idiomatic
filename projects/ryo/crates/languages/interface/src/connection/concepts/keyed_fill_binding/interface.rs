//! Keyed readers preserve the selected provider behind an opaque factory result.
use crate::connection::concepts::fill_binding::interface::FillBindingServicePort;
use crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort;
use crate::walk::interface::WalkServicePort;
use ryo_relations::catalog::types::{CatalogMembership, Column};
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort;

/// A binding with at least one declared key and a worker-owned selector.
pub trait KeyedFillBindingServicePort: FillBindingServicePort
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Advertise the keyed columns without opening a file or allocating a row sink.
    fn key_columns(&self) -> &'static [Column];

    /// Borrow the selected sink and selector for exactly this reader's lifetime.
    type KeyedReader<'a, Out, Selector>: From<(&'a Self, &'a mut Out, &'a Selector)>
        + for<'f> KeyedFillItemServicePort<
            Provider = Self,
            Instruments = Self::Instruments,
            Relation = Self::Relation,
            File<'f> = Self::File<'f>,
        >
    where
        Self: 'a,
        Selector: WalkServicePort + 'a,
        Out: RowsServicePort<<Self::Relation as RelationsItem>::Row> + 'a;
}
