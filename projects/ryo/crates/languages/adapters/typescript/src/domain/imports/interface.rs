//! Contract for extracting TypeScript import bindings and module sources.
use super::types::TypeScriptImportSource;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::StaticImportRow;
use ryo_language::Symbol;

/// Operations reading import bindings and module specifiers from a TypeScript syntax tree.
pub(crate) trait ImportsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all static import rows for the requested file.
    type StaticImportRows<'a, Out:RowsServicePort<StaticImportRow>+'a>:From<(&'a Self,&'a mut Out)>+StaticImportRowsServicePort where Self:'a;

    /// Iterates each imported binding node (or `at` itself for a side-effect import).
    fn imports<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Local binding symbol of an import specifier, or unknown for dynamic `import(..)`/`require(..)`.
    fn import_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;

    /// Module source symbol of an import declaration, dynamic `import(..)`, or `require(..)`.
    fn import_source(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> TypeScriptImportSource;
}

/// Borrow the destination for the current file.
pub(crate) trait StaticImportRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn static_import_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
