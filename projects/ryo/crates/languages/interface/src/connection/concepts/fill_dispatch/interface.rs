//! Relation filling through a typed catalog item.
use crate::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use crate::connection::types::Fill;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_symbols::intern::types::Dictionary;

/// Resolve whole-relation demand uniformly for every reader.
pub trait FillDispatchServicePort: FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Read the whole relation when all rows were requested directly.
    fn fill_all(&mut self, file: &mut Self::File<'_>, words: &mut Dictionary) -> Fill;
    /// Read the whole relation when the caller asked for a narrower key.
    fn fill_for_key(&mut self, file: &mut Self::File<'_>, words: &mut Dictionary) -> Fill;
}
