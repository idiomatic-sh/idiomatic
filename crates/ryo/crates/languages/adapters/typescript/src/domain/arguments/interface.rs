//! Contract for reading call arguments in a TypeScript syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Operations over call arguments in TypeScript ASTs.
pub(crate) trait Arguments {
    /// Iterates argument nodes of the call or `new` expression at `call`.
    fn arguments_of<'a>(
        &self,
        tree: &'a TypeScriptFile<'_>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// Identifier passed by `argument` (unwrapping spreads), or `NO_SYMBOL` otherwise.
    fn passed(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        argument: Position,
    ) -> Symbol;
}
