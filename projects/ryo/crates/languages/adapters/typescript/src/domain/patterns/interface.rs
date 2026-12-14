//! Contract for reading lazily parsed regular-expression pattern elements.

use super::types::PatternRole;
use crate::domain::file_view::types::{PatternElementFact, TypeScriptFile};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Symbol;

/// Operations over lazily parsed regular-expression pattern elements.
pub(crate) trait PatternsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: ryo_language::Instruments;

    /// Project all `pattern_parse` rows of one file.
    fn pattern_parse_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternParseRow>,
    );

    /// Project all `pattern_syntax` rows of one file.
    fn pattern_syntax_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternSyntaxRow>,
    );

    /// Project all `pattern_child` rows of one file.
    fn pattern_child_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternChildRow>,
    );

    /// Source spelling of `element` interned into `symbols`.
    fn text(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        element: &PatternElementFact,
    ) -> Symbol;
    /// Role of `element` under its parent pattern node.
    fn role(&self, element: &PatternElementFact) -> PatternRole;
    /// Interned field name for `element`'s role under its parent pattern node.
    fn field(
        &self,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        element: &PatternElementFact,
    ) -> Symbol;
}
