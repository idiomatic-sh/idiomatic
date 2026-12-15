//! Contract for extracting decorator call argument text.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    DecoratesRow, Dictionary, Instruments as InstrumentsPort, Position, Rows, Symbol,
};

/// Operations reading decorator arguments from a TypeScript syntax tree.
pub(crate) trait DecorationsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all decorates rows for the requested file.
    fn decorates_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<DecoratesRow>,
    );

    /// Text between the parentheses of the decorator call at `at`, or empty if not a call.
    fn arguments(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
}
