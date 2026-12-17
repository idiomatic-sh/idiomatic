//! Relation filling through a typed catalog item.
use instrumentation::Instruments;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_symbols::intern::types::Dictionary;

/// A worker-owned reader that streams one catalog relation into a caller-provided sink.
pub trait FillItemServicePort
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Provider whose binding produced this reader.
    type Provider: FillBindingFactory;
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;

    /// Instrument family of this worker and its request dictionary.
    type Instruments: Instruments;
    /// Provider model borrowed for the visit, independent of the worker's concrete type.
    type File<'f>;

    /// Writes every row of `Self::Relation` for the open file.
    fn fill(&mut self, file: &mut Self::File<'_>, words: &mut Dictionary);
}

/// Bind a provider's concrete row destination without erasing the reader or the row type.
pub trait FillBindingFactory {
    /// Reader holding both the shared provider and the borrowed destination.
    type Reader<'a, Out, Selector>: From<(&'a Self, &'a mut Out, Selector)>
    where
        Self: 'a,
        Out: 'a;
}
