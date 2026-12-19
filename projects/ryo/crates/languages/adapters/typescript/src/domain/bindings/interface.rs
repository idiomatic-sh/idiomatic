//! Contract for binding definitions, resolution lookups, and execution phases in TypeScript trees.
use super::types::{BindingCertainty, BindingState, BindingWordCache, Definition};
use crate::domain::file_view::types::{ReferenceFact, TypeScriptFile};
use crate::domain::model::types::{BindingIndex, BoundName};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::NameText;
use ryo_language::Offset;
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

    /// Candidate declarations whose primary declaration starts at `first`.
    fn candidates_at<'i>(&self, index: &'i BindingIndex, first: Offset) -> &'i [BoundName];

    /// Primary declaration position that reference `at` resolves to, if any.
    fn declaration(
        &self,
        tree: &TypeScriptFile<'_>,
        index: &BindingIndex,
        at: Position,
    ) -> Option<Position>;

    /// Interns a constant reference context word using the per-file `cache`.
    fn cached_context(
        &self,
        symbols: &mut WordSink<'_>,
        cache: &mut BindingWordCache,
        word: NameText<'static>,
    ) -> Symbol;

    /// Classifies `fact` using an already-interned `name` without re-searching `semantics.references`.
    fn classify_reference(
        &self,
        symbols: &WordSink<'_>,
        index: &BindingIndex,
        fact: &ReferenceFact,
        name: Symbol,
    ) -> BindingState;

    /// Interns a binding state constant symbol using the per-file `cache`.
    fn cached_state(
        &self,
        symbols: &mut WordSink<'_>,
        cache: &mut BindingWordCache,
        state: BindingState,
    ) -> Symbol;

    /// Nearest enclosing function execution boundary, or file root.
    fn phase(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position;

    /// Nearest enclosing function execution boundary starting from an already-located lexical `scope`.
    fn phase_from_scope(&self, tree: &TypeScriptFile<'_>, scope: Position) -> Position;

    /// Interns a binding certainty constant symbol using the per-file `cache`.
    fn cached_certainty(
        &self,
        symbols: &mut WordSink<'_>,
        cache: &mut BindingWordCache,
        certainty: BindingCertainty,
    ) -> Symbol;
}
