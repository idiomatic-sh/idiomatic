//! Private column operations used by the catalog.
use crate::catalog::types::{CatalogMembership, Relation};
use crate::cells::interface::RelationsItem;
use core::num::NonZeroU32;

/// Bind the catalog identity to the marker that owns the columns and row encoding.
pub(crate) trait RelationDeclaration
where
    CatalogMembership: From<[Self::Item; 0]>,
{
    /// The registered relation accepted by this declaration.
    type Item: ErasedColumns + RelationsItem;
    /// Catalog identity in declaration order.
    const ID: Relation = <Self::Item as ErasedColumns>::ID;
}

/// Whether a relation declares a single unique column and its one-based ordinal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UniqueColumnOrdinal {
    /// No single column uniquely identifies rows of this relation.
    None,
    /// One-based position of the column whose values are unique under the declared form.
    Ordinal(NonZeroU32),
}

/// The catalog borrows these erased identities without allocating a column vector.
pub(crate) trait ErasedColumns: Sized
where
    CatalogMembership: From<[Self; 0]>,
{
    /// Relation to which the erased columns belong.
    const ID: Relation;
    /// One-based position of the column whose values are unique under the declared form.
    const UNIQUE_ORDINAL: UniqueColumnOrdinal;
}
