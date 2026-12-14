//! Contract for binding definitions, resolution lookups, and execution phases in TypeScript trees.

use super::types::Definition;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::types::{BindingIndex, BoundName};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};
use std::cell::{Ref, RefCell};

/// Operations over lexical bindings and semantic resolutions in a TypeScript syntax tree.
pub(crate) trait BindingsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Definitions bound by declaration `at`.
    fn definitions<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Definition> + 'a;

    /// Lazily builds and borrows the file's `BindingIndex`.
    fn indexed<'m>(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        cell: &'m RefCell<BindingIndex>,
    ) -> Ref<'m, BindingIndex>;

    /// Candidate declarations that reference `at` resolves to.
    fn candidates<'i>(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        index: &'i BindingIndex,
        at: Position,
    ) -> &'i [BoundName];

    /// Primary declaration position that reference `at` resolves to, if any.
    fn declaration(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        index: &BindingIndex,
        at: Position,
    ) -> Option<Position>;

    /// Context word symbol (`value`, `type`, `write`, `read-write`) for reference `at`.
    fn context(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;

    /// Binding state symbol (`unique-declaration`, `alternative-declarations`, `builtin`, `unbound`).
    fn state(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        index: &BindingIndex,
        at: Position,
    ) -> Symbol;

    /// Nearest enclosing function execution boundary, or file root.
    fn phase(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;

    /// Certainty word symbol (`unique` or `alternative`) for `candidates`.
    fn certainty(
        &self,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        candidates: &[BoundName],
    ) -> Symbol;
}
