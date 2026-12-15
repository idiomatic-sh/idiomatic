//! Contract for reading call arguments in a TypeScript syntax tree.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    CallArgumentRow, Dictionary, Instruments as InstrumentsPort, Position, Rows, Symbol,
};

/// Operations over call arguments in TypeScript ASTs.
pub(crate) trait CallArgumentReaderServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all call argument rows for the requested file.
    fn call_argument_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<CallArgumentRow>,
    );

    /// Iterates argument nodes of the call or `new` expression at `call`.
    fn arguments_of<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Identifier passed by `argument` (unwrapping spreads), or `NO_SYMBOL` otherwise.
    fn passed(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        argument: Position,
    ) -> Symbol;
}
