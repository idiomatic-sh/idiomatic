//! Private column operations used by the catalog.
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::{CatalogMembership, Relation};
use core::num::NonZeroU32;
use ryo_table::table::schema::ColumnNumber;

/// Bind the catalog identity to the marker that owns the columns and row encoding.
pub(crate) trait RelationDeclaration
where
    CatalogMembership: From<[Self::Item; 0]>,
{
    /// The registered relation accepted by this declaration.
    type Item: ErasedColumns;
    /// Catalog identity in declaration order.
    const ID: Relation = <Self::Item as ErasedColumns>::ID;
}

/// The catalog borrows these erased identities without allocating a column vector.
pub(crate) trait ErasedColumns: RelationsItem
where
    CatalogMembership: From<[Self; 0]>,
{
    /// Relation to which the erased columns belong.
    const ID: Relation;
    /// One-based position of the column whose values are unique under the declared form.
    const UNIQUE_ORDINAL: Option<NonZeroU32>;
    /// Zero-based index of the typed column in this declaration.
    fn ordinal(&self, column: Self::Column) -> ColumnNumber;
}
