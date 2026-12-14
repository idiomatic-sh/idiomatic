//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, Dictionary, Elements, FillItem, Instruments, Position, Symbol, Symbols,
};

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
        words: &mut Dictionary<impl Instruments>,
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

/// Each getter lends a reader for this worker's recorder and any borrowed file.
macro_rules! reader {
    ($kit:ident, $relation:ident) => {
        impl for<'a> FillItem<
            Instruments = $kit,
            Relation = ryo_language::$relation,
            File<'a> = FileParts<'a>,
        >
    };
}

/// Typed relation readers selected when the provider builds a worker.
pub(crate) trait RelationReadersServicePort<I: Instruments> {
    /// Reader for `annotates`.
    fn annotates(&self) -> &reader!(I, Annotates);
    /// Reader for `assigns`.
    fn assigns(&self) -> &reader!(I, Assigns);
    /// Reader for `attribute_path`.
    fn attribute_path(&self) -> &reader!(I, AttributePath);
    /// Reader for `call_argument`.
    fn call_argument(&self) -> &reader!(I, CallArgument);
    /// Reader for `comment`.
    fn comment(&self) -> &reader!(I, Comment);
    /// Reader for `decorates`.
    fn decorates(&self) -> &reader!(I, Decorates);
    /// Reader for `defines`.
    fn defines(&self) -> &reader!(I, Defines);
    /// Reader for `expression_shape`.
    fn expression_shape(&self) -> &reader!(I, ExpressionShape);
    /// Reader for `function`.
    fn function(&self) -> &reader!(I, Function);
    /// Reader for `inherits`.
    fn inherits(&self) -> &reader!(I, Inherits);
    /// Reader for `numeric_literal`.
    fn numeric_literal(&self) -> &reader!(I, NumericLiteral);
    /// Reader for `parameter`.
    fn parameter(&self) -> &reader!(I, Parameter);
    /// Reader for `reference`.
    fn reference(&self) -> &reader!(I, Reference);
    /// Reader for `resolves`.
    fn resolves(&self) -> &reader!(I, Resolves);
    /// Reader for `scope`.
    fn scope(&self) -> &reader!(I, Scope);
    /// Reader for `source_location`.
    fn source_location(&self) -> &reader!(I, SourceLocation);
    /// Reader for `static_call`.
    fn static_call(&self) -> &reader!(I, StaticCall);
    /// Reader for `static_import`.
    fn static_import(&self) -> &reader!(I, StaticImport);
    /// Reader for `string_literal`.
    fn string_literal(&self) -> &reader!(I, StringLiteral);
    /// Reader for `syntax_error`.
    fn syntax_error(&self) -> &reader!(I, SyntaxError);
    /// Reader for `visibility`.
    fn visibility(&self) -> &reader!(I, Visibility);
}
