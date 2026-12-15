//! Implementation of `FileViewServicePort`: splitting a walked Rust file view, iterating positions, and converting cells.

use super::interface::{FileViewServicePort, RelationScopeServicePort};
use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, Dictionary, ElementReads, Elements, Instruments, Position, Symbol, SymbolTable,
    SymbolText, Symbols, TextBytes, Tree,
};

/// Walked-file access shared by all readers on a worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, E, S, D> {
    /// Resolve worker-local spellings.
    dictionaries: D,
    /// The provider's recorder.
    instruments: I,
    /// Traversal of original and expanded elements.
    elements: E,
    /// Resolve symbol bytes from the source or the derived table.
    symbols: S,
}

impl<D: ryo_language::Dictionaries, I: Instruments, E, S> FileViewService<I, E, S, D> {
    /// Bind the worker's recorder and traversal policy.
    pub(super) const fn new(instruments: I, dictionaries: D, elements: E, symbols: S) -> Self {
        Self {
            dictionaries,
            instruments,
            elements,
            symbols,
        }
    }
}

impl<D: ryo_language::Dictionaries, I: Instruments, E: ElementReads, S: SymbolTable>
    FileViewServicePort for FileViewService<I, E, S, D>
{
    fn clear_symbols(&self, symbols: &mut Symbols) {
        self.symbols.clear_symbols(symbols);
    }

    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a> {
        FileParts {
            tree: Tree {
                elements: &*file.elements,
                source: file.source,
                file: file.file,
            },
            symbols: &mut *file.symbols,
            model: &mut *file.model,
        }
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        let own = u32::try_from(self.elements.positions(elements).count()).unwrap_or(u32::MAX);
        let end = match scope {
            VisitScope::WithExpansions => u32::from(self.elements.end_of(elements)),
            VisitScope::OwnOnly => own,
        };
        (0_u32..end).map(Position::from)
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: ryo_language::NameText<'_>,
    ) -> Symbol {
        self.symbols.intern_derived(symbols, source, text)
    }

    /// Read source or derived spelling from this worker's symbol table.
    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        value: Symbol,
    ) -> SymbolText<'a> {
        self.symbols.text_of(symbols, source, value)
    }

    fn cell(
        &self,
        value: Symbol,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary,
    ) -> Symbol {
        match self.text_of(symbols, source, value) {
            SymbolText::Text(text) => {
                let id = self
                    .dictionaries
                    .intern(words, TextBytes::from(<&str>::from(text).as_bytes()));
                Symbol::from(u32::from(id))
            }
            SymbolText::NoBytes | SymbolText::NotUtf8 => Symbol::NO_SYMBOL,
        }
    }

    fn fill_relation<'a>(
        &'a self,
        file: &'a mut RustFile<'_>,
    ) -> impl RelationScopeServicePort + 'a {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViewService.fill_relation)
            )));
        RelationSpan {
            parts: self.split(file),
            instruments: &self.instruments,
            start: Some(start),
        }
    }
}

/// Keep the measurement open across the caller's typed row dispatch.
struct RelationSpan<'a, I: Instruments> {
    /// Keep the file borrow with the measurement that covers its use.
    parts: FileParts<'a>,
    /// Recorder that started the span.
    instruments: &'a I,
    /// Consumed once when the reader returns.
    start: Option<I::Start>,
}

impl<I: Instruments> RelationScopeServicePort for RelationSpan<'_, I> {
    fn parts(&mut self) -> FileParts<'_> {
        (&mut self.parts).into()
    }
}

impl<I: Instruments> Drop for RelationSpan<'_, I> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.instruments.leave(start, &[]);
        }
    }
}
