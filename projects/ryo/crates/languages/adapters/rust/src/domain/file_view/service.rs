//! Implementation of `FileView`: splitting a walked Rust file view, iterating positions, and converting cells.

use super::interface::{FileCell, FileView, RustFill};
use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{
    ByteSlice, ByteSpan, CatalogMembership, DeclarationKind, Dictionary, ElementReads as _,
    ElementReadsService, Elements, FileId, Flag, Integer, Intern as _, NO_SYMBOL, NodeId,
    ParameterKind, Position, RelationsItem, Rows, Symbol, SymbolTable as _, SymbolTableService,
    SymbolText, Symbols, TextBytes, Tree,
};

/// Stateless service implementing `FileView`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileViewService;

impl FileView for FileViewService {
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

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        let own =
            u32::try_from(ElementReadsService.positions(elements).count()).unwrap_or(u32::MAX);
        let end = match scope {
            VisitScope::WithExpansions => u32::from(ElementReadsService.end_of(elements)),
            VisitScope::OwnOnly => own,
        };
        (0_u32..end).map(Position::from)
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

    fn fill_relation<F>(
        &self,
        instruments: &impl ryo_language::Instruments,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<<F::Relation as RelationsItem>::Row>,
    ) where
        F: RustFill,
        CatalogMembership: From<[F::Relation; 0]>,
    {
        let start = instruments.enter(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.fill_relation)
        )));
        F::fill(instruments, file, words, rows);
        instruments.leave(start, &[]);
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
