//! Contract for extracting decorator call argument text.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations reading decorator arguments from a TypeScript syntax tree.
pub(crate) trait Decorations {
    /// Text between the parentheses of the decorator call at `at`, or empty if not a call.
    fn arguments(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;
}
