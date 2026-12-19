//! Contract for reading declaration visibilities (`export`, `export default`, accessibility modifiers).
use super::types::Visible;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::VisibilityRow;

/// Operations extracting visibility modifiers from a TypeScript syntax tree.
pub(crate) trait VisibilitiesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all visibility rows for the requested file.
    type VisibilityRows<'a, Out: RowsServicePort<VisibilityRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + VisibilityRowsServicePort
    where
        Self: 'a;

    /// Iterates every visibility entry emitted for declaration/export node `at`.
    fn visible<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Visible> + 'a;

    /// Byte span covered by `visible`.
    fn span(&self, visible: &Visible) -> ByteSpan;

    /// Interned visibility keyword text (space-separated) for `visible`.
    fn written(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        visible: &Visible,
    ) -> Symbol;
}

/// Borrow the destination for the current file.
pub(crate) trait VisibilityRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn visibility_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
