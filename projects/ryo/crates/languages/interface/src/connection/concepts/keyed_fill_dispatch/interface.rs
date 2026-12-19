//! Relation filling through a typed catalog item.
use crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort as KeyedFillItem;
use crate::connection::types::Fill;
use ryo_operators::prepare::types::Demand;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_symbols::intern::types::Dictionary;

/// Resolve keyed demand uniformly for readers with declared keys.
pub trait KeyedFillDispatchServicePort: KeyedFillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Dispatch a declared key. An undeclared key falls back to the full relation.
    fn filled_keyed(
        &mut self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
    ) -> Fill;
}
