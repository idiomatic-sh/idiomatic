//! Contract for reading directive prologues in TypeScript files and function bodies.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations identifying prologue directives in a TypeScript syntax tree.
pub(crate) trait ProloguesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Stream the requested rows for one complete file.
    fn directive_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DirectiveRow>,
    );

    /// Interned text of the directive at `at` (between quotes, unescaped), when it sits in a prologue.
    fn directive(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;

    /// Empty argument symbol for a prologue directive.
    fn argument(&self, symbols: &mut WordSink<'_, impl ryo_language::Instruments>) -> Symbol;
}
