//! Contract for extracting decorator call argument text.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations reading decorator arguments from a TypeScript syntax tree.
pub(crate) trait DecorationsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Stream all decorates rows for the requested file.
    fn decorates_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DecoratesRow>,
    );

    /// Text between the parentheses of the decorator call at `at`, or empty if not a call.
    fn arguments(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
}
