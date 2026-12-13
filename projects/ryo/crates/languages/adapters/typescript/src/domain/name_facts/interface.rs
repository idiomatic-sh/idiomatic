//! Contract for extracting names, bindings, parameters, comments, and bases from TypeScript trees.

use super::types::{Assignment, NameReference, TokenSpelling};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{DeclarationKind, NameText, Position, Symbol};

/// Operations extracting static names and syntactic roles from a TypeScript tree.
pub(crate) trait NameFacts {
    /// File writer associated with these syntax readers.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteNameFacts;
    /// Borrow the enclosing worker's kit for a file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Direct AST node children of `at`, excluding tokens and extras.
    fn nodes<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Exact source spelling of `at`.
    fn text<'a>(
        &self,
        tree: &TypeScriptFile<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> TokenSpelling<'a>;
    /// Interns the source spelling of `at`.
    fn written(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Unknown symbol for dynamic or anonymous names.
    fn unknown(&self) -> Symbol;
    /// Decoded identifier or literal string symbol for `at`.
    fn identifier(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Decoded string literal or static template literal symbol for `at`.
    fn string(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;
    /// Comment body with leading/trailing delimiters stripped.
    fn comment_content<'a>(&self, raw: NameText<'a>) -> NameText<'a>;
    /// Direct child token of `at` matching `spelling`.
    fn token(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        spelling: TokenSpelling<'_>,
    ) -> Option<Position>;
    /// First identifier child of `at` starting before `before`.
    fn name_before(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        before: Option<Position>,
    ) -> Option<Position>;
    /// Static dotted target symbol for calls, decorators, and heritage clauses.
    fn target(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Parameter AST nodes of a callable node `at`.
    fn parameters<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Simple parameter name symbol, or unknown for destructured parameters.
    fn parameter_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Binding identifier positions within pattern `at`.
    fn bindings<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Declared binding positions owned by declaration `at`.
    fn declared<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Catalog `DeclarationKind` for declaration node `at`.
    fn declaration_kind(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> DeclarationKind;
    /// Whether identifier `at` is a reference use or a binding/property key.
    fn referenced(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameReference;
    /// Direct string literal assignment pair at `at`, if any.
    fn assignment(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Assignment>;
    /// Explicit base class/interface heritage nodes of `at`.
    fn bases<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}

/// File-level writers for the name facts of the requested syntax tree.
pub(crate) trait WriteNameFacts {
    /// Write the parameter rows of one TypeScript file.
    fn parameter_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
    );
    /// Write the annotates rows of one TypeScript file.
    fn annotates_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::AnnotatesRow>,
    );
    /// Write the inherits rows of one TypeScript file.
    fn inherits_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::InheritsRow>,
    );
}
