//! Contract for extracting decorator call argument text.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::DecoratesRow;
use ryo_language::Dictionary;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Operations reading decorator arguments from a TypeScript syntax tree.
pub(crate) trait DecorationsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all decorates rows for the requested file.
    type DecoratesRows<'a, Out: RowsServicePort<DecoratesRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + DecoratesRowsServicePort
    where
        Self: 'a;

    /// Text between the parentheses of the decorator call at `at`, or empty if not a call.
    fn arguments(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
}

/// Borrow the destination for the current file.
pub(crate) trait DecoratesRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn decorates_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
