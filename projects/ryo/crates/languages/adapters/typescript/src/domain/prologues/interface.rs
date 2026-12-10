//! Contract for reading directive prologues in TypeScript files and function bodies.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations identifying prologue directives in a TypeScript syntax tree.
pub(crate) trait Prologues {
    /// Interned text of the directive at `at` (between quotes, unescaped), when it sits in a prologue.
    fn directive(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Option<Symbol>;

    /// Empty argument symbol for a prologue directive.
    fn argument(&self, tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>) -> Symbol;
}
