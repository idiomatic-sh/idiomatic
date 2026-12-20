//! Contract for extracting names, bindings, parameters, comments, and bases from TypeScript trees.
use super::types::{
    FoundAssignment, FoundIdentifier, FoundString, FoundToken, NameReference, TokenSpelling,
};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::AnnotatesRow;
use ryo_language::DeclarationKind;
use ryo_language::Dictionary;
use ryo_language::InheritsRow;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::NameText;
use ryo_language::ParameterRow;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Operations extracting static names and syntactic roles from a TypeScript tree.
pub(crate) trait NameFactsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Direct AST node children of `at`, excluding tokens and extras.
    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Exact source spelling of `at`.
    fn text<'a>(&self, tree: &TypeScriptFile<'a>, at: Position) -> TokenSpelling<'a>;
    /// Interns the source spelling of `at`.
    fn written(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
    /// Unknown symbol for dynamic or anonymous names.
    fn unknown(&self) -> Symbol;
    /// Decoded identifier or literal string symbol for `at`.
    fn identifier(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
    /// Decoded string literal or static template literal symbol for `at`.
    fn string(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> FoundString;
    /// Comment body with leading/trailing delimiters stripped.
    fn comment_content<'a>(&self, raw: NameText<'a>) -> NameText<'a>;
    /// Direct child token of `at` matching `spelling`.
    fn token(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        spelling: TokenSpelling<'_>,
    ) -> FoundToken;
    /// First identifier child of `at` starting before `before`.
    fn name_before(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        before: FoundToken,
    ) -> FoundIdentifier;
    /// Static dotted target symbol for calls, decorators, and heritage clauses.
    fn target(&self, tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>, at: Position)
    -> Symbol;
    /// Parameter AST nodes of a callable node `at`.
    fn parameters<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Simple parameter name symbol, or unknown for destructured parameters.
    fn parameter_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
    /// Binding identifier positions within pattern `at`.
    fn bindings<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Declared binding positions owned by declaration `at`.
    fn declared<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Catalog `DeclarationKind` for declaration node `at`.
    fn declaration_kind(&self, tree: &TypeScriptFile<'_>, at: Position) -> DeclarationKind;
    /// Whether identifier `at` is a reference use or a binding/property key.
    fn referenced(&self, tree: &TypeScriptFile<'_>, at: Position) -> NameReference;
    /// Direct string literal assignment pair at `at`, if any.
    fn assignment(&self, tree: &TypeScriptFile<'_>, at: Position) -> FoundAssignment;
    /// Explicit base class/interface heritage nodes of `at`.
    fn bases<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Write the parameter rows of one TypeScript file.
    type ParameterRows<'a, Out: RowsServicePort<ParameterRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + ParameterRowsServicePort
    where
        Self: 'a;
    /// Write the annotates rows of one TypeScript file.
    type AnnotatesRows<'a, Out: RowsServicePort<AnnotatesRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + AnnotatesRowsServicePort
    where
        Self: 'a;
    /// Write the inherits rows of one TypeScript file.
    type InheritsRows<'a, Out: RowsServicePort<InheritsRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + InheritsRowsServicePort
    where
        Self: 'a;
}

/// Borrow the destination for the current file.
pub(crate) trait ParameterRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn parameter_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}

/// Borrow the destination for the current file.
pub(crate) trait AnnotatesRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn annotates_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}

/// Borrow the destination for the current file.
pub(crate) trait InheritsRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn inherits_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
