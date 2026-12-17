//! Contract for reading call arguments in a TypeScript syntax tree.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::CallArgumentRow;
use ryo_language::Dictionary;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Operations over call arguments in TypeScript ASTs.
pub(crate) trait CallArgumentReaderServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all call argument rows for the requested file.
    type CallArgumentRows<'a, Out:RowsServicePort<CallArgumentRow>+'a>:From<(&'a Self,&'a mut Out)>+CallArgumentRowsServicePort where Self:'a;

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

/// Borrow the destination for the current file.
pub(crate) trait CallArgumentRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn call_argument_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
