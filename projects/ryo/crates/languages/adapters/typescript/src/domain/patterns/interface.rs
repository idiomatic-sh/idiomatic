//! Contract for reading lazily parsed regular-expression pattern elements.

use super::types::PatternRole;
use crate::domain::file_view::types::{PatternElementFact, TypeScriptFile};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Symbol;

/// Operations over lazily parsed regular-expression pattern elements.
pub(crate) trait Patterns {
    /// Source spelling of `element` interned into `symbols`.
    fn text(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        element: &PatternElementFact,
    ) -> Symbol;
    /// Role of `element` under its parent pattern node.
    fn role(&self, element: &PatternElementFact) -> PatternRole;
    /// Interned field name for `element`'s role under its parent pattern node.
    fn field(&self, symbols: &mut WordSink<'_>, element: &PatternElementFact) -> Symbol;
}
