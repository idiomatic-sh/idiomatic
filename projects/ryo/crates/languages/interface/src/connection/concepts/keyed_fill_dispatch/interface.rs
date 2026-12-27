//! Relation filling through a typed catalog item.
use crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort as KeyedFillItem;
use crate::connection::types::{Fill, FillContext};
use ryo_relations::catalog::types::CatalogMembership;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;

/// Resolve keyed demand uniformly for readers with declared keys.
pub trait KeyedFillDispatchServicePort: KeyedFillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Read the whole relation when all rows were requested directly.
    fn fill_all(&mut self, context: FillContext<'_, Self::File<'_>>) -> Fill;
    /// Dispatch a declared key; an undeclared key reads the full relation.
    fn fill_by_key(
        &mut self,
        context: FillContext<'_, Self::File<'_>>,
        column: ColumnNumber,
        key: CellWord,
    ) -> Fill;
}
