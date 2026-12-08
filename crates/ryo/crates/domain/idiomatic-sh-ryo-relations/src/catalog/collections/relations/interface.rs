//! Sealed membership and the row schema.

use crate::catalog::types::{
    Class, Column, FactForm, Relation, RelationNotes, RowScope, TreeColumn,
};

/// Membership witness supplied by an admitted item.
#[derive(Clone, Copy, Debug)]
pub struct CatalogMembership(());

/// Issue the sealed witness only for the catalog's declared member types.
macro_rules! admissions {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        $($( impl From<[crate::$module::$item; 0]> for CatalogMembership {
            fn from(_: [crate::$module::$item; 0]) -> Self { Self(()) }
        } )*)*
    };
}
each_relation!(admissions);

/// One relation's declaration, implemented only by this crate's items (sealed); a language is generic over it, never
/// `dyn`, so writing a row is monomorphic.
pub trait RelationsItem: Sized + 'static
where
    CatalogMembership: From<[Self; 0]>,
{
    /// The relation's row struct, one pub field per column.
    type Row;
    /// The relation's column enum, one unit variant per column.
    type Column: Copy;
    /// A row's cells as table words (`[CellWord; N]` on the stack).
    type Words: AsRef<[ryo_table::table::types::CellWord]>;
    /// The relation's class.
    const CLASS: Class;
    /// Per file or per project.
    const SCOPE: RowScope;
    /// Whether filling needs the reader's notes.
    const NOTES: RelationNotes;
    /// How rows come about; carries the extent or the size.
    const FORM: FactForm;
    /// The columns a fill by key is promised on (not uniqueness).
    const KEYS: &'static [Column];
    /// Which columns map to which tree node column, for node tables.
    const NODE_COLUMNS: &'static [TreeColumn<Self::Column>];
    /// A row's cells as words; called once per row a language writes.
    fn words(row: Self::Row) -> Self::Words;
    /// The relation this item declares.
    fn relation() -> Relation;
    /// The item's columns in row order, a static slice.
    fn columns() -> &'static [Self::Column];
    /// The cell kinds in row order.
    fn kinds() -> &'static [ryo_table::table::types::CellKind];
    /// The cell kind of one column.
    fn kind(column: Self::Column) -> ryo_table::table::types::CellKind;
}

/// The catalog borrows these erased identities without allocating a column vector.
pub(crate) trait ErasedColumns: RelationsItem
where
    CatalogMembership: From<[Self; 0]>,
{
    /// The same column order as the typed item, tagged with the relation.
    const COLUMNS: &'static [Column];
    /// One-based position of the column whose values are unique under the declared form.
    const UNIQUE_ORDINAL: Option<core::num::NonZeroU32>;
    /// The column’s zero-based position in its declared schema.
    fn ordinal(column: Self::Column) -> ryo_table::ColumnNumber;
}
