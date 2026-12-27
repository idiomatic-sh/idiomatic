//! Relation filling through a typed catalog item.
use crate::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use crate::connection::types::FillContext;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::catalog::types::Column;
use ryo_table::table::types::CellWord;

/// Collection-member item implemented by `fills!` when one or more key clauses are present.
pub trait KeyedFillItemServicePort: FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Columns for which this item provides a dedicated keyed fill body.
    const KEYS: &'static [Column];

    /// Writes only the rows whose `column` equals `key`.
    fn fill_key(&mut self, context: FillContext<'_, Self::File<'_>>, column: Column, key: CellWord);
}
