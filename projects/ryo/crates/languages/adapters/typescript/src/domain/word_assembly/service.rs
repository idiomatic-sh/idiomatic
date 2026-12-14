//! Build a name in the shared word buffer and intern its completed suffix.

use super::constants::SELECTION;
use super::interface::WordAssemblyServicePort;
use super::types::NameMark;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{
    ByteSlice, Intern as _, Lookup as _, NameText, Offset, Symbol, TextBytes, TextId,
};

/// Assembles composite words on one worker.
#[derive(Clone, Debug)]
pub(super) struct WordAssemblyService<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> WordAssemblyService<I>
where
    I: ryo_language::Instruments,
{
    /// Bind the recorder once for this worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> WordAssemblyServicePort for WordAssemblyService<I>
where
    I: ryo_language::Instruments,
{
    type Instruments = I;

    fn begin_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>) -> NameMark {
        NameMark(words.built.0.len())
    }

    fn push_text(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) {
        words.built.0.push_str(<&str>::from(text));
    }

    fn push_span(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) {
        self.push_text(words, source.row_text(start, end));
    }

    fn push_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>, symbol: Symbol) {
        let bytes = words.words.text(TextId::from(u32::from(symbol)));
        if let Ok(spelling) = std::str::from_utf8(<&[u8]>::from(bytes)) {
            words.built.0.push_str(spelling);
        }
    }

    fn end_name(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        from: NameMark,
    ) -> Symbol {
        let text = words.built.0.get(from.0..).unwrap_or_default();
        let id = words.words.intern(TextBytes::from(text.as_bytes()));
        words.built.0.truncate(from.0);
        Symbol::from(u32::from(id))
    }

    fn selection(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        left: Symbol,
        right: Symbol,
    ) -> Symbol {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WordAssemblyService.selection)
            )));
        let mark = self.begin_name(words);
        self.push_name(words, left);
        self.push_text(words, NameText::from(SELECTION));
        self.push_name(words, right);
        let target = self.end_name(words, mark);
        self.instruments.leave(start, &[]);
        target
    }
}
