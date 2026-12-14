//! Contract for assembling interned names.

use super::types::NameMark;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{ByteSlice, NameText, Offset, Symbol};

/// Build names inside a reusable file buffer.
pub(crate) trait WordAssemblyServicePort: Clone + Send + Sync + 'static {
    /// Worker recorder for composite targets.
    type Instruments: ryo_language::Instruments;
    /// Begins a name made of parts: where its parts start.
    fn begin_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>) -> NameMark;

    /// Adds a text to the name being made.
    fn push_text(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    );

    /// Adds the bytes `start..end` of `source` to the name being made.
    fn push_span(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    );

    /// Adds the text of a cell to the name being made.
    fn push_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>, symbol: Symbol);

    /// The cell of the name made from the parts since `from`.
    fn end_name(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        from: NameMark,
    ) -> Symbol;

    /// Join a receiver and member name with a dot.
    fn selection(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        left: Symbol,
        right: Symbol,
    ) -> Symbol;
}
