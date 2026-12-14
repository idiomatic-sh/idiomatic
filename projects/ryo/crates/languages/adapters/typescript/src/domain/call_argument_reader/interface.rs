//! Contract for reading call arguments in a TypeScript syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations over call arguments in TypeScript ASTs.
pub(crate) trait CallArgumentReaderServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Stream all call argument rows for the requested file.
    fn call_argument_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
    );

    /// Iterates argument nodes of the call or `new` expression at `call`.
    fn arguments_of<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Identifier passed by `argument` (unwrapping spreads), or `NO_SYMBOL` otherwise.
    fn passed(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        argument: Position,
    ) -> Symbol;
}
