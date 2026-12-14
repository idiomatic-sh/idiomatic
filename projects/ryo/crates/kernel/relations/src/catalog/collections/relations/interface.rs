//! Private column operations used by the catalog.

use crate::catalog::interface::RelationsItem;
use crate::catalog::types::CatalogMembership;

/// The catalog borrows these erased identities without allocating a column vector.
pub(crate) trait ErasedColumns: RelationsItem
where
    CatalogMembership: From<[Self; 0]>,
{
    /// One-based position of the column whose values are unique under the declared form.
    const UNIQUE_ORDINAL: Option<core::num::NonZeroU32>;
    /// The column’s zero-based position in its declared schema.
    fn ordinal(column: Self::Column) -> ryo_table::ColumnNumber;
}
