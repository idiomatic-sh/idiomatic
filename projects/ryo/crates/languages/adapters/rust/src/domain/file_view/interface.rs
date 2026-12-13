//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileParts, RustFile, VisitScope};
use crate::domain::declarations::types::Implementation;
use ryo_language::{
    AnnotatesRow, AssignsRow, ByteSlice, CallArgumentRow, CatalogMembership, DecoratesRow,
    DefinesRow, Dictionary, Elements, FunctionRow, InheritsRow, ParameterRow, Position,
    ReferenceRow, RelationsItem, Rows, ScopeRow, StaticCallRow, Symbols, Tree,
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
    /// Splits `file` into independent borrows of its tree, symbols, model, and finished `FileTree`.
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a>;

    /// Syntax kind stored for the current position.
    fn element_kind(&self, elements: &Elements, at: Position) -> ryo_language::KindBits;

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
pub(crate) trait FileView:
    ReadFile + WriteScopes + WriteBindings + WriteDeclarations + WriteReferences + WriteNumbers
{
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

/// Stream scopes in source order, one relation per request.
pub(crate) trait WriteScopes {
    /// Edges between a lexical scope and its enclosing scope.
    fn scope_rows(&self, file: FileParts<'_>, rows: &mut impl Rows<ScopeRow>);
    /// Named functions in source order.
    fn function_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<FunctionRow>,
    );
}

/// Stream bindings in source order, one relation per request.
pub(crate) trait WriteBindings {
    /// Parameters in binding order, with a receiver first when present.
    fn parameter_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ParameterRow>,
    );
    /// Written type annotations for bindings and return types.
    fn annotates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<AnnotatesRow>,
    );
    /// Direct assignments of string literals to names.
    fn assigns_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<AssignsRow>,
    );
}

/// Stream declarations in source order, one relation per request.
pub(crate) trait WriteDeclarations {
    /// The trait the `impl` at `at` implements, written before its `for`: what inherits it is the declaration of the type it is
    /// implemented for when that is a plain name the file declares once, otherwise (a type of another file or crate, a generic parameter, a
    /// reference, a slice) the `impl` itself.
    fn implementation(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> Option<Implementation>;
    /// Declared names with refinements and lexical owners.
    fn defines_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DefinesRow>,
    );
    /// Supertrait and implementation targets in syntax order.
    fn inherits_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<InheritsRow>,
    );
}

/// Write each relation in syntax order without collecting an intermediate result.
pub(crate) trait WriteReferences {
    /// Path references, including the expanded syntax of the file.
    fn reference_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    );
    /// Written call targets in unexpanded syntax.
    fn static_call_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<StaticCallRow>,
    );
    /// Arguments in parameter order, including each method receiver.
    fn call_argument_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<CallArgumentRow>,
    );
    /// Attributes of named declarations in declaration order.
    fn decorates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DecoratesRow>,
    );
}

/// Stream stored numeric facts after parsing.
pub(crate) trait WriteNumbers {
    /// Write stored numbers in syntax order and report unread numbers.
    fn numeric_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::NumericLiteralRow>,
    );
}
