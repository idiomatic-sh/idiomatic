//! Intern ordered spellings with the symbol table selected at registration.
use super::interface::TokenWords;
use crate::author::concepts::derived_symbol::interface::DerivedSymbolServicePort;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::types::ByteSlice;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{NO_SYMBOL, Symbol};

/// Interns one ordered spelling batch using the worker's instrument selection.
#[derive(Debug)]
pub struct TokenWordsService<I, S> {
    /// Recorder selected once with the walk.
    instruments: I,
    /// Interns derived spellings into the current file.
    symbols: S,
}

impl<I: Instruments, S> TokenWordsService<I, S> {
    /// Bind token recording and symbol interning at registration.
    pub const fn new(instruments: I, symbols: S) -> Self {
        Self {
            instruments,
            symbols,
        }
    }
}

impl<I: Instruments, S: DerivedSymbolServicePort + Send + Sync> TokenWords
    for TokenWordsService<I, S>
{
    /// Reuses the worker buffer and preserves an output slot for each omitted spelling.
    fn collect_words<'s>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = SymbolText<'s>>,
        words: &mut Vec<Symbol>,
    ) {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::TokenWords));
        words.clear();
        words.reserve(spellings.len());
        for spelling in spellings {
            words.push(match spelling {
                SymbolText::Text(text) => self.symbols.intern_derived(symbols, source, text),
                SymbolText::NoBytes | SymbolText::NotUtf8 => NO_SYMBOL,
            });
        }
        let value = CountAmount::from(u64::try_from(words.len()).unwrap_or(u64::MAX));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Elements),
                value,
            }],
        );
    }
}
