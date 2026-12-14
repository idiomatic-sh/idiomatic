//! Contract for building structural shape keys over TypeScript syntax trees.

use super::types::ShapeKeyBuffer;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Position;

/// Operations building structural shape keys for TypeScript AST nodes.
pub(crate) trait ExpressionShapesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Stream the requested rows for one complete file.
    fn expression_shape_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
    );

    /// Emits all shape words for `at` into `key`; returns `None` if a child class is missing.
    fn words(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> Option<()>;
}
