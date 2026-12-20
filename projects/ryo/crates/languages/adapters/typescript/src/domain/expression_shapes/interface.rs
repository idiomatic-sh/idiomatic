//! Contract for building structural shape keys over TypeScript syntax trees.
use super::types::{ShapeKeyBuffer, ShapeWordsOutcome};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::ExpressionShapeRow;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::RowsServicePort;
/// Operations building structural shape keys for TypeScript AST nodes.
pub(crate) trait ExpressionShapesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream the requested rows for one complete file.
    type ExpressionShapeRows<'a, Out:RowsServicePort<ExpressionShapeRow>+'a>:From<(&'a Self,&'a mut Out)>+ExpressionShapeRowsServicePort where Self:'a;

    /// Emits all shape words for `at` into `key`; returns `MissingChild` if a child class is missing.
    fn words(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        symbols: &mut WordSink<'_>,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> ShapeWordsOutcome;
}

/// Borrow the destination for the current file.
pub(crate) trait ExpressionShapeRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn expression_shape_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
