//! Relation filling through a typed catalog item.
use crate::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use crate::connection::types::{Fill, FillContext};
use ryo_relations::catalog::types::CatalogMembership;

/// Resolve whole-relation demand uniformly for every reader.
pub trait FillDispatchServicePort: FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Read the whole relation when all rows were requested directly.
    fn fill_all(&mut self, context: FillContext<'_, Self::File<'_>>) -> Fill;
    /// Read the whole relation when the caller asked for a narrower key.
    fn fill_for_key(&mut self, context: FillContext<'_, Self::File<'_>>) -> Fill;
}
