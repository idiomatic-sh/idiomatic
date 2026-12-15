//! Contract for building structural shape keys over TypeScript syntax trees.
use super::types::ShapeKeyBuffer;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    Dictionary, ExpressionShapeRow, Instruments as InstrumentsPort, Position, Rows,
};

/// Operations building structural shape keys for TypeScript AST nodes.
pub(crate) trait ExpressionShapesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream the requested rows for one complete file.
    fn expression_shape_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<ExpressionShapeRow>,
    );

    /// Emits all shape words for `at` into `key`; returns `None` if a child class is missing.
    fn words(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        symbols: &mut WordSink<'_>,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> Option<()>;
}
