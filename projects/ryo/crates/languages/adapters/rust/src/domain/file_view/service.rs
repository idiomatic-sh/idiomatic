//! Implementation of `FileView`: splitting a walked Rust file view, iterating positions, and converting cells.

use super::interface::{FileCell, FileView, ReadFile, RustFill, RustFillRows};
use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, ByteSpan, CatalogMembership, DeclarationKind, Diagnostic, Dictionary,
    ElementReads as _, Elements, FileId, Flag, Integer, Intern as _, NO_SYMBOL, NodeId,
    ParameterKind, Position, RelationsItem, Rows, Symbol, SymbolTable as _, SymbolTableService,
    SymbolText, Symbols, TextBytes, Tree,
};

impl<Q: crate::domain::rust_syntax::interface::RustSyntax> ReadFile for Q {
    fn syntax(&self) -> &impl crate::domain::rust_syntax::interface::RustSyntax {
        self
    }
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a> {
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

    fn element_kind(&self, elements: &Elements, at: Position) -> ryo_language::KindBits {
        self.elements().kind_at(elements, at)
    }

    fn element_span(&self, elements: &Elements, at: Position) -> ByteSpan {
        ByteSpan {
            start: self.elements().start_at(elements, at),
            end: self.elements().end_at(elements, at),
        }
    }

    fn file_diagnostics<'e>(
        &self,
        elements: &'e Elements,
    ) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        self.elements().diagnostics(elements)
    }

    fn child_positions<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'e {
        self.elements().children(elements, at)
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        // Own traversal follows the reader's exact positions. Including expansions
        // reads every physical slot through the end of the adopted segments.
        let own = (scope == VisitScope::OwnOnly).then(|| self.elements().positions(elements));
        let end = match scope {
            VisitScope::WithExpansions => u32::from(self.elements().end_of(elements)),
            VisitScope::OwnOnly => 0,
        };
        own.into_iter()
            .flatten()
            .chain((0_u32..end).map(Position::from))
    }

    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> T
    where
        T: FileCell,
    {
        value.cell(symbols, source, words)
    }
}
/// Per-worker dispatcher for the typed Rust relation readers.
pub(crate) struct FileViewService<I, V, W> {
    /// Recorder selected with the walk.
    pub(crate) instruments: I,
    /// Reader selected at the same composition root.
    reader: V,
    /// Specialized row writers selected at construction.
    pub(crate) writers: W,
}

impl<I: ryo_language::Instruments, V, W> FileViewService<I, V, W> {
    /// Bind the view and recorder once for this walk.
    #[must_use = "retain the dispatcher on the walk"]
    pub(crate) const fn new(reader: V, instruments: I, writers: W) -> Self {
        Self {
            instruments,
            reader,
            writers,
        }
    }
}

impl<I: ryo_language::Instruments, V: ReadFile, W> ReadFile for FileViewService<I, V, W> {
    fn syntax(&self) -> &impl crate::domain::rust_syntax::interface::RustSyntax {
        self.reader.syntax()
    }
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a> {
        self.reader.split(file)
    }

    fn element_kind(&self, elements: &Elements, at: Position) -> ryo_language::KindBits {
        self.reader.element_kind(elements, at)
    }

    fn element_span(&self, elements: &Elements, at: Position) -> ByteSpan {
        self.reader.element_span(elements, at)
    }

    fn file_diagnostics<'e>(
        &self,
        elements: &'e Elements,
    ) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        self.reader.file_diagnostics(elements)
    }

    fn child_positions<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'e {
        self.reader.child_positions(elements, at)
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        self.reader.visited(elements, scope)
    }
    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> T
    where
        T: FileCell,
    {
        self.reader.cell(value, symbols, source, words)
    }
}
impl<I: ryo_language::Instruments, V: ReadFile, W> FileView for FileViewService<I, V, W> {
    fn fill_relation<F>(
        &self,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<F::Relation as RelationsItem>::Row>,
    ) where
        F: RustFill,
        Self: RustFillRows<F>,
        CatalogMembership: From<[F::Relation; 0]>,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViewService.fill_relation)
            )));
        <Self as RustFillRows<F>>::fill(self, file, words, rows);
        self.instruments.leave(start, &[]);
    }
}

impl FileCell for Symbol {
    fn cell(
        self,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> Self {
        match SymbolTableService.text_of(symbols, source, self) {
            SymbolText::Text(text) => {
                let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
                Symbol::from(u32::from(id))
            }
            SymbolText::NoBytes | SymbolText::NotUtf8 => NO_SYMBOL,
        }
    }
}

/// Implements `FileCell` as an identity conversion for non-symbol column types.
macro_rules! plain_cells {
    ($($kind:ty),* $(,)?) => {$(
        impl FileCell for $kind {
            fn cell(self, _symbols: &Symbols, _source: ByteSlice<'_>, _words: &mut Dictionary<impl ryo_language::Instruments>) -> Self {
                self
            }
        }
    )*};
}

plain_cells!(
    NodeId,
    ByteSpan,
    FileId,
    Flag,
    Integer,
    ParameterKind,
    DeclarationKind
);
