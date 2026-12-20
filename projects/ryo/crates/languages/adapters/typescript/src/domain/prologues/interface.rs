//! Contract for reading directive prologues in TypeScript files and function bodies.
use super::types::PrologueDirective;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::DirectiveRow;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Operations identifying prologue directives in a TypeScript syntax tree.
pub(crate) trait ProloguesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream the requested rows for one complete file.
    type DirectiveRows<'a, Out: RowsServicePort<DirectiveRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + DirectiveRowsServicePort
    where
        Self: 'a;

    /// Interned text of the directive at `at` (between quotes, unescaped), when it sits in a prologue.
    fn directive(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> PrologueDirective;

    /// Empty argument symbol for a prologue directive.
    fn argument(&self, symbols: &mut WordSink<'_>) -> Symbol;
}

/// Borrow the destination for the current file.
pub(crate) trait DirectiveRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn directive_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
