//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, CatalogMembership, Dictionary, Elements, Position, RelationsItem, Rows, Symbol,
    Symbols,
};

/// Per-relation filler implemented by every Rust relation item over `FileParts`.
pub(crate) trait RustFill
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;

    /// Fills `rows` from `file`, interning any derived text in `words`.
    fn fill(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
    );
}

/// Operations over a walked Rust file view.
pub(crate) trait FileViewServicePort {
    /// Splits `file` into independent borrows of its tree, symbols and model.
    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a>;

    /// Iterates element positions in preorder according to `scope`.
    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position>;

    /// Record derived text using the same symbol table that resolves the resulting cell.
    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: ryo_language::NameText<'_>,
    ) -> Symbol;

    /// Intern the source text of a symbol in the per-file dictionary.
    fn cell(
        &self,
        value: Symbol,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> Symbol;

    /// Lend a split view to one relation and measure its lifetime through the last row.
    #[must_use = "hold the relation scope until the last row has been written"]
    fn fill_relation<'a>(
        &'a self,
        file: &'a mut RustFile<'_>,
    ) -> impl RelationScopeServicePort + 'a;
}

/// The split data cannot outlive the measured scope that lends it.
pub(crate) trait RelationScopeServicePort {
    /// Reborrow the file for the duration of the relation read.
    fn parts(&mut self) -> FileParts<'_>;
}

/// Typed relation readers selected when the provider builds a worker.
pub(crate) trait RelationReadersServicePort {
    /// Reader for `annotates`.
    fn annotates(&self) -> &impl RustFill<Relation = ryo_language::Annotates>;
    /// Reader for `assigns`.
    fn assigns(&self) -> &impl RustFill<Relation = ryo_language::Assigns>;
    /// Reader for `attribute_path`.
    fn attribute_path(&self) -> &impl RustFill<Relation = ryo_language::AttributePath>;
    /// Reader for `call_argument`.
    fn call_argument(&self) -> &impl RustFill<Relation = ryo_language::CallArgument>;
    /// Reader for `comment`.
    fn comment(&self) -> &impl RustFill<Relation = ryo_language::Comment>;
    /// Reader for `decorates`.
    fn decorates(&self) -> &impl RustFill<Relation = ryo_language::Decorates>;
    /// Reader for `defines`.
    fn defines(&self) -> &impl RustFill<Relation = ryo_language::Defines>;
    /// Reader for `expression_shape`.
    fn expression_shape(&self) -> &impl RustFill<Relation = ryo_language::ExpressionShape>;
    /// Reader for `function`.
    fn function(&self) -> &impl RustFill<Relation = ryo_language::Function>;
    /// Reader for `inherits`.
    fn inherits(&self) -> &impl RustFill<Relation = ryo_language::Inherits>;
    /// Reader for `numeric_literal`.
    fn numeric_literal(&self) -> &impl RustFill<Relation = ryo_language::NumericLiteral>;
    /// Reader for `parameter`.
    fn parameter(&self) -> &impl RustFill<Relation = ryo_language::Parameter>;
    /// Reader for `reference`.
    fn reference(&self) -> &impl RustFill<Relation = ryo_language::Reference>;
    /// Reader for `resolves`.
    fn resolves(&self) -> &impl RustFill<Relation = ryo_language::Resolves>;
    /// Reader for `scope`.
    fn scope(&self) -> &impl RustFill<Relation = ryo_language::Scope>;
    /// Reader for `source_location`.
    fn source_location(&self) -> &impl RustFill<Relation = ryo_language::SourceLocation>;
    /// Reader for `static_call`.
    fn static_call(&self) -> &impl RustFill<Relation = ryo_language::StaticCall>;
    /// Reader for `static_import`.
    fn static_import(&self) -> &impl RustFill<Relation = ryo_language::StaticImport>;
    /// Reader for `string_literal`.
    fn string_literal(&self) -> &impl RustFill<Relation = ryo_language::StringLiteral>;
    /// Reader for `syntax_error`.
    fn syntax_error(&self) -> &impl RustFill<Relation = ryo_language::SyntaxError>;
    /// Reader for `visibility`.
    fn visibility(&self) -> &impl RustFill<Relation = ryo_language::Visibility>;
}
