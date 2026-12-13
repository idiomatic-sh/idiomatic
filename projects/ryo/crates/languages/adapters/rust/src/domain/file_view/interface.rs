//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, CatalogMembership, Dictionary, Elements, Position, RelationsItem, Rows, Symbols,
};

/// Value convertible into a cell stored in the per-file dictionary.
pub(crate) trait FileCell {
    /// Converts `self` using `symbols`, `source`, and the per-file `words` dictionary.
    fn cell(
        self,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> Self;
}

/// Per-relation filler implemented by every Rust relation item over `RustFile`.
pub(crate) trait RustFill
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;

    /// Fills `rows` from `file`, interning any derived text in `words`.
    fn fill(
        instruments: &impl ryo_language::Instruments,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
    );
}

/// Operations over a walked Rust file view.
pub(crate) trait FileView {
    /// Splits `file` into independent borrows of its tree, symbols, model, and finished `FileTree`.
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a>;

    /// Iterates element positions in preorder according to `scope`.
    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position>;

    /// Converts a typed row value into its per-file dictionary representation.
    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> T
    where
        T: FileCell;

    /// Runs a relation filler `F` over `file`, writing its rows into `rows`.
    fn fill_relation<F>(
        &self,
        instruments: &impl ryo_language::Instruments,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<F::Relation as RelationsItem>::Row>,
    ) where
        F: RustFill,
        CatalogMembership: From<[F::Relation; 0]>;
}
