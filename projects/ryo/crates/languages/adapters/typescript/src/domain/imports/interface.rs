//! Contract for extracting TypeScript import bindings and module sources.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations reading import bindings and module specifiers from a TypeScript syntax tree.
pub(crate) trait ImportsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Stream all static import rows for the requested file.
    fn static_import_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    );

    /// Iterates each imported binding node (or `at` itself for a side-effect import).
    fn imports<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Local binding symbol of an import specifier, or unknown for dynamic `import(..)`/`require(..)`.
    fn import_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;

    /// Module source symbol of an import declaration, dynamic `import(..)`, or `require(..)`.
    fn import_source(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;
}
