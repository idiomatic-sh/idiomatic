//! Relation filling through a typed catalog item.
use crate::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use crate::connection::types::Fill;
use ryo_operators::prepare::types::Demand;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_symbols::intern::types::Dictionary;

/// Resolve whole-relation demand uniformly for every reader.
pub trait FillDispatchServicePort: FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Read the whole relation and report whether the caller asked for a narrower key.
    fn filled(
        &mut self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
    ) -> Fill;
}
