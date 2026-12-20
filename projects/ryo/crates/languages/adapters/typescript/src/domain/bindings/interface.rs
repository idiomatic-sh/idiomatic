//! Contract for binding definitions, resolution lookups, and execution phases in TypeScript trees.
use super::types::{Definition, ReferenceContext, ResolvedDeclaration};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::types::{BindingIndex, BoundName};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::Symbol;

/// Operations over lexical bindings and semantic resolutions in a TypeScript syntax tree.
pub(crate) trait BindingsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Definitions bound by declaration `at`.
    fn definitions<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Definition> + 'a;

    /// Lazily populates the file's `BindingIndex` if pending.
    fn indexed(&self, tree: &TypeScriptFile<'_>, index: &mut BindingIndex);

    /// Candidate declarations that reference `at` resolves to.
    fn candidates<'i>(
        &self,
        tree: &TypeScriptFile<'_>,
        index: &'i BindingIndex,
        at: Position,
    ) -> &'i [BoundName];

    /// Primary declaration position that reference `at` resolves to, if any.
    fn declaration(
        &self,
        tree: &TypeScriptFile<'_>,
        index: &BindingIndex,
        at: Position,
    ) -> ResolvedDeclaration;

    /// Context word symbol (`value`, `type`, `write`, `read-write`) for reference `at`.
    fn context(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> ReferenceContext;

    /// Binding state symbol (`unique-declaration`, `alternative-declarations`, `builtin`, `unbound`).
    fn state(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        index: &BindingIndex,
        at: Position,
    ) -> Symbol;

    /// Nearest enclosing function execution boundary, or file root.
    fn phase(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position;

    /// Certainty word symbol (`unique` or `alternative`) for `candidates`.
    fn certainty(&self, symbols: &mut WordSink<'_>, candidates: &[BoundName]) -> Symbol;
}
