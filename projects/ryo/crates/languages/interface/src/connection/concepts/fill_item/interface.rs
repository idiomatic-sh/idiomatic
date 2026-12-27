//! Relation filling through a typed catalog item.
use crate::connection::types::FillContext;
use instrumentation::Instruments;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;

/// A worker-owned reader that streams one catalog relation into a caller-provided sink.
pub trait FillItemServicePort
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Provider whose binding produced this reader.
    type Provider;
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;

    /// Instrument family of this worker and its request dictionary.
    type Instruments: Instruments;
    /// Provider model borrowed for the visit, independent of the worker's concrete type.
    type File<'f>;

    /// Writes every row of `Self::Relation` for the open file.
    fn fill(&mut self, context: FillContext<'_, Self::File<'_>>);
}
