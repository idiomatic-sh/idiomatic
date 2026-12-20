//! Implementation of `FileViewServicePort`: splitting a walked Rust file view, iterating positions, and converting cells.
use super::interface::{FileViewServicePort, RelationScopeServicePort};
use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TableOrdinal;
use ryo_language::TextBytes;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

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

impl<D: Dictionaries, I: Instruments, E, S> FileViewService<I, E, S, D> {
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

impl<'a, Span> AsMut<FileParts<'a>> for FileViewService<Span, (), (), FileParts<'a>> {
    fn as_mut(&mut self) -> &mut FileParts<'a> {
        &mut self.dictionaries
    }
}

impl<'a, Span> RelationScopeServicePort<'a> for FileViewService<Span, (), (), FileParts<'a>> {
    fn parts_mut(&mut self) -> &mut FileParts<'a> {
        &mut self.dictionaries
    }
}

impl<D: Dictionaries, I: Instruments, E: ElementReads, S: SymbolTable> FileViewServicePort
    for FileViewService<I, E, S, D>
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
        let own = TableOrdinal::from_index(self.elements.positions(elements).count()).0;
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
        text: NameText<'_>,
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
    ) -> impl RelationScopeServicePort<'a> + 'a {
        let start = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.fill_relation)
        )));
        FileViewService {
            instruments: start,
            dictionaries: self.split(file),
            elements: (),
            symbols: (),
        }
    }
}
