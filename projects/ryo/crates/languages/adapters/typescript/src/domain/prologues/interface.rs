//! Contract for reading directive prologues in TypeScript files and function bodies.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    Dictionary, DirectiveRow, Instruments as InstrumentsPort, Position, Rows, Symbol,
};

/// Operations identifying prologue directives in a TypeScript syntax tree.
pub(crate) trait ProloguesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream the requested rows for one complete file.
    fn directive_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<DirectiveRow>,
    );

    /// Interned text of the directive at `at` (between quotes, unescaped), when it sits in a prologue.
    fn directive(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Option<Symbol>;

    /// Empty argument symbol for a prologue directive.
    fn argument(&self, symbols: &mut WordSink<'_>) -> Symbol;
}
