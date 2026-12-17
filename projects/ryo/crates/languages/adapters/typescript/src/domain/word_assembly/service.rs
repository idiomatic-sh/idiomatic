//! Build a name in the shared word buffer and intern its completed suffix.
use super::constants::SELECTION;
use super::interface::WordAssemblyServicePort;
use super::types::NameMark;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

/// Assembles composite words on one worker.
#[derive(Clone, Debug)]
pub(super) struct WordAssemblyService<I, D> {
    /// Resolve worker-local spellings.
    dictionaries: D,
    /// Recorder selected by the worker.
    instruments: I,
}

impl<D: Dictionaries, I> WordAssemblyService<I, D>
where
    I: Instruments,
{
    /// Bind the recorder once for this worker.
    pub(super) const fn new(instruments: I, dictionaries: D) -> Self {
        Self {
            dictionaries,
            instruments,
        }
    }
}

impl<D: Dictionaries, I> WordAssemblyServicePort for WordAssemblyService<I, D>
where
    I: Instruments,
{
    type Instruments = I;

    fn begin_name(&self, words: &mut WordSink<'_>) -> NameMark {
        NameMark(words.built.0.len())
    }

    fn push_text(&self, words: &mut WordSink<'_>, text: NameText<'_>) {
        words.built.0.push_str(<&str>::from(text));
    }

    fn push_span(
        &self,
        words: &mut WordSink<'_>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) {
        self.push_text(
            words,
            NameText::from(SymbolText::from((source, start, end))),
        );
    }

    fn push_name(&self, words: &mut WordSink<'_>, symbol: Symbol) {
        let bytes = TextBytes::from(&words.words[TextId::from(u32::from(symbol))]);
        if let Ok(spelling) = std::str::from_utf8(<&[u8]>::from(bytes)) {
            words.built.0.push_str(spelling);
        }
    }

    fn end_name(&self, words: &mut WordSink<'_>, from: NameMark) -> Symbol {
        let text = words.built.0.get(from.0..).unwrap_or_default();
        let id = self
            .dictionaries
            .intern(words.words, TextBytes::from(text.as_bytes()));
        words.built.0.truncate(from.0);
        Symbol::from(u32::from(id))
    }

    fn selection(&self, words: &mut WordSink<'_>, left: Symbol, right: Symbol) -> Symbol {
        let start = self.instruments.enter(PointName::from(concat!(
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
