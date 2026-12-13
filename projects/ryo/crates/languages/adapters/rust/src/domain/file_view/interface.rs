//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, ByteSpan, CatalogMembership, Diagnostic, Dictionary, Elements, Position,
    RelationsItem, Rows, Symbols,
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

/// Associates a Rust relation marker with its catalog row type.
pub(crate) trait RustFill
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;
}
/// A worker-owned implementation of the selected relation.
pub(crate) trait RustFillRows<F: RustFill>
where
    CatalogMembership: From<[F::Relation; 0]>,
{
    /// Fills `rows` from `file`, interning any derived text in `words`.
    fn fill(
        &self,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<F::Relation as RelationsItem>::Row>,
    );
}

/// Operations over a walked Rust file view.
pub(crate) trait ReadFile {
    /// Rust grammar operations bound to this reader.
    fn syntax(&self) -> &impl crate::domain::rust_syntax::interface::RustSyntax;

    /// Splits `file` into independent borrows of its tree, symbols, model, and finished `FileTree`.
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a>;

    /// Syntax kind stored for the current position.
    fn element_kind(&self, elements: &Elements, at: Position) -> ryo_language::KindBits;

    /// Byte range occupied by this element in the source.
    fn element_span(&self, elements: &Elements, at: Position) -> ByteSpan;

    /// Parser diagnostics in insertion order.
    fn file_diagnostics<'e>(
        &self,
        elements: &'e Elements,
    ) -> impl Iterator<Item = Diagnostic<'e>> + 'e;

    /// Direct children in source order.
    fn child_positions<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'e;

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
}
/// Split a walked file and dispatch its worker-bound relation readers.
pub(crate) trait FileView: ReadFile {
    /// Runs a relation filler `F` over `file`, writing its rows into `rows`.
    fn fill_relation<F>(
        &self,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<F::Relation as RelationsItem>::Row>,
    ) where
        F: RustFill,
        Self: RustFillRows<F>,
        CatalogMembership: From<[F::Relation; 0]>;
}
