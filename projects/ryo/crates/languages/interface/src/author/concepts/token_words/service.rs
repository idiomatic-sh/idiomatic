//! Intern a complete ordered batch on one worker.
use super::interface::TokenWordsServicePort;
use super::types::{TokenWordBuffer, TokenWordSpelling};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::NameText;
/// Collector retaining the edge-selected table and recorder.
#[derive(Clone)]
pub(super) struct TokenWordsService<S, I> {
    /// Selected spelling policy.
    table: S,
    /// Worker recorder.
    instruments: I,
}
impl<S: SymbolTableServicePort, I: Instruments> TokenWordsService<S, I> {
    /// Use the selected table for ordered token interning.
    pub(super) const fn new(table: S, instruments: I) -> Self {
        Self { table, instruments }
    }
}
impl<S: SymbolTableServicePort + Clone, I: Instruments> TokenWordsServicePort
    for TokenWordsService<S, I>
{
    type Table = S;
    fn manifest_symbols(&self) -> Self::Table {
        self.table.clone()
    }

    fn collect_words<'s, 'out>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = TokenWordSpelling<'s>>,
        words: &'out mut TokenWordBuffer,
    ) -> &'out [Symbol] {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::TokenWords));
        words.0.clear();
        words.0.reserve(spellings.len());
        for spelling in spellings {
            words.0.push(match spelling {
                TokenWordSpelling::Omitted => Symbol::NO_SYMBOL,
                TokenWordSpelling::Source(span) => self
                    .table
                    .intern_source(symbols, source, span.start, span.end),
                TokenWordSpelling::Text(text) => self.table.intern_derived(symbols, source, text),
            });
        }
        let value = CountAmount::from(u64::try_from(words.0.len()).unwrap_or(u64::MAX));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Elements),
                value,
            }],
        );
        &words.0
    }
}

impl<'a> From<Option<NameText<'a>>> for TokenWordSpelling<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        value.map_or(Self::Omitted, Self::Text)
    }
}
