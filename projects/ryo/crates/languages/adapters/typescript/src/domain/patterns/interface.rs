//! Contract for reading regular-expression pattern nodes embedded in a TypeScript file tree.

use super::types::PatternRole;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Flag, Integer, Position, Symbol};

/// Operations over embedded regular-expression pattern nodes.
pub(crate) trait Patterns {
    /// Nearest enclosing non-pattern carrier node for `at`.
    fn carrier(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position;
    /// Numeric value carried by pattern node `at` (code point or group index), or `0`.
    fn value(&self, tree: &TypeScriptFile<'_>, at: Position) -> Integer;
    /// Source spelling of pattern node `at`.
    fn text(&self, tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>, at: Position) -> Symbol;
    /// Whether `at` is nested under another pattern node rather than directly under its carrier.
    fn nested(&self, tree: &TypeScriptFile<'_>, at: Position) -> Flag;
    /// Role of `at` under its parent pattern node.
    fn role(&self, tree: &TypeScriptFile<'_>, at: Position) -> PatternRole;
    /// Interned field name for `at`'s role under its parent pattern node.
    fn field(&self, tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>, at: Position) -> Symbol;
}
