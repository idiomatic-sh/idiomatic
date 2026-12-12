//! Contract for building structural shape keys over TypeScript syntax trees.

use super::types::ShapeKeyBuffer;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Position;

/// Operations building structural shape keys for TypeScript AST nodes.
pub(crate) trait ExpressionShapes {
    /// Stream the requested rows for one complete file.
    fn expression_shape_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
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
