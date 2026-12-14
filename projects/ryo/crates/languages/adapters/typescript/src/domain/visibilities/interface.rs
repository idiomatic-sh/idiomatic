//! Contract for reading declaration visibilities (`export`, `export default`, accessibility modifiers).

use super::types::Visible;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{ByteSpan, Position, Symbol};

/// Operations extracting visibility modifiers from a TypeScript syntax tree.
pub(crate) trait VisibilitiesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Stream all visibility rows for the requested file.
    fn visibility_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::VisibilityRow>,
    );

    /// Iterates every visibility entry emitted for declaration/export node `at`.
    fn visible<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Visible> + 'a;

    /// Byte span covered by `visible`.
    fn span(&self, visible: &Visible) -> ByteSpan;

    /// Interned visibility keyword text (space-separated) for `visible`.
    fn written(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        visible: &Visible,
    ) -> Symbol;
}
