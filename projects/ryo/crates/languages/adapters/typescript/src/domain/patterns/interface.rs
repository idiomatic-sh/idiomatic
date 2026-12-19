//! Contract for reading lazily parsed regular-expression pattern elements.
use super::types::PatternRole;
use crate::domain::file_view::types::{PatternElementFact, TypeScriptFile};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::PatternChildRow;
use ryo_language::PatternParseRow;
use ryo_language::PatternSyntaxRow;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Operations over lazily parsed regular-expression pattern elements.
pub(crate) trait PatternsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Project all `pattern_parse` rows of one file.
    type PatternParseRows<'a, Out:RowsServicePort<PatternParseRow>+'a>:From<(&'a Self,&'a mut Out)>+PatternParseRowsServicePort where Self:'a;

    /// Project all `pattern_syntax` rows of one file.
    type PatternSyntaxRows<'a, Out:RowsServicePort<PatternSyntaxRow>+'a>:From<(&'a Self,&'a mut Out)>+PatternSyntaxRowsServicePort where Self:'a;

    /// Project all `pattern_child` rows of one file.
    type PatternChildRows<'a, Out:RowsServicePort<PatternChildRow>+'a>:From<(&'a Self,&'a mut Out)>+PatternChildRowsServicePort where Self:'a;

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

/// Borrow the destination for the current file.
pub(crate) trait PatternParseRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn pattern_parse_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}

/// Borrow the destination for the current file.
pub(crate) trait PatternSyntaxRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn pattern_syntax_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}

/// Borrow the destination for the current file.
pub(crate) trait PatternChildRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn pattern_child_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
