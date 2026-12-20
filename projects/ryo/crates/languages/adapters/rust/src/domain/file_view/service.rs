//! Implementation of `FileViewServicePort`: splitting a walked Rust file view, iterating positions, and converting cells.
use super::interface::{FileViewServicePort, RelationScopeServicePort};
use super::types::{FileParts, RustFile, VisitScope};
use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort;
use crate::domain::spelling::types::DeclarationState;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Element, EmbeddedSpans, FileColumns};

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

impl<D: Dictionaries, I: Instruments, E: Columns, S: SpellingServicePort> FileViewServicePort
    for FileViewService<I, E, S, D>
{
    fn clear_symbols(&self, symbols: &mut NameBuffer) {
        symbols.text.0.clear();
        symbols.declarations.clear();
        symbols.indexed = DeclarationState::Unbuilt;
    }

    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a> {
        FileParts {
            tree: RustTree {
                elements: file.elements,
                source: file.source,
                file: file.file,
            },
            symbols: &mut *file.symbols,
            model: &mut *file.model,
        }
    }

    fn visited(&self, elements: &FileColumns, scope: VisitScope) -> impl Iterator<Item = Position> {
        // Each root starts a separate preorder. Child ordinals let us climb
        // to the next sibling without allocating a traversal stack.
        let first = (u32::from(self.elements.own_end(elements)) > 0).then_some(Position::from(0));
        let expansions = EmbeddedSpans::from(elements)
            .take(if scope == VisitScope::WithExpansions {
                usize::MAX
            } else {
                0
            })
            .map(|segment| segment.root);
        first.into_iter().chain(expansions).flat_map(move |root| {
            std::iter::successors(Some(root), move |&at| {
                let mut row = Element::from((elements, at));
                if let Some(child) = row.children.first() {
                    return Some(*child);
                }
                let mut cursor = at;
                while cursor != root {
                    cursor = row.parent;
                    let next = usize::try_from(u32::from(row.ordinal))
                        .unwrap_or(usize::MAX)
                        .checked_add(1)?;
                    row = Element::from((elements, cursor));
                    if let Some(sibling) = row.children.get(next) {
                        return Some(*sibling);
                    }
                }
                None
            })
        })
    }

    fn derived(&self, names: &mut NameBuffer, text: NameText<'_>) -> RustSpelling {
        self.symbols.derived(names, text)
    }
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        Symbol::from(u32::from(
            self.dictionaries
                .intern(words, TextBytes::from(<&str>::from(text).as_bytes())),
        ))
    }
    /// Borrow text from the original source or the derived name buffer.
    fn text_of<'a>(
        &self,
        symbols: &'a NameBuffer,
        source: ByteSlice<'a>,
        value: RustSpelling,
    ) -> SymbolText<'a> {
        self.symbols.text_of(symbols, source, value)
    }

    fn cell(
        &self,
        value: RustSpelling,
        symbols: &NameBuffer,
        source: ByteSlice<'_>,
        words: &mut Dictionary,
    ) -> Symbol {
        match self.text_of(symbols, source, value) {
            SymbolText::Text(text) => self.word(words, text),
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
