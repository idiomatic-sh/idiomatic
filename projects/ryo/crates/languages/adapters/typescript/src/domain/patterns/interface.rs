//! Contract for reading lazily parsed regular-expression pattern elements.
use super::types::PatternRole;
use crate::domain::file_view::types::{PatternElementFact, TypeScriptFile};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    Dictionary, Instruments as InstrumentsPort, PatternChildRow, PatternParseRow, PatternSyntaxRow,
    Rows, Symbol,
};

/// Operations over lazily parsed regular-expression pattern elements.
pub(crate) trait PatternsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Project all `pattern_parse` rows of one file.
    fn pattern_parse_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<PatternParseRow>,
    );

    /// Project all `pattern_syntax` rows of one file.
    fn pattern_syntax_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<PatternSyntaxRow>,
    );

    /// Project all `pattern_child` rows of one file.
    fn pattern_child_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<PatternChildRow>,
    );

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
