//! Contract for reading declaration visibilities (`export`, `export default`, accessibility modifiers).
use super::types::Visible;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    ByteSpan, Dictionary, Instruments as InstrumentsPort, Position, Rows, Symbol, VisibilityRow,
};

/// Operations extracting visibility modifiers from a TypeScript syntax tree.
pub(crate) trait VisibilitiesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream all visibility rows for the requested file.
    fn visibility_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<VisibilityRow>,
    );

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
