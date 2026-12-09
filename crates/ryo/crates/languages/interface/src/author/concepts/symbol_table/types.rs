//! Data types for per-file symbol storage, place lookups, and decoded symbol text.

use crate::author::types::{Bytes, NameNote};
use hashbrown::HashTable;
use ryo_relations::{NamePlace, Symbol, TextHash};
use ryo_table::{CellWord, NameText, Offset};

/// Outcome of resolving a cross-file or per-file `Name` to its stored `NamePlace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceLookup {
    /// Resolved to an existing source or derived location.
    Found(NamePlace),
    /// Marked as a cross-file derived name, but the cross-file pool lacks a derived entry there.
    NoCrossFilePlace,
    /// File-local place index was not present in the supplied places slice.
    NoFilePlace,
}

/// Outcome of borrowing the UTF-8 text of an interned `Symbol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolText<'a> {
    /// Valid UTF-8 spelling borrowed from source, derived storage, or closed vocabulary.
    Text(NameText<'a>),
    /// No byte slice exists for this symbol handle.
    NoBytes,
    /// Underlying bytes exist but are not valid UTF-8.
    NotUtf8,
}

/// Per-file symbol table holding source spans, derived spellings, vocabulary cache, and notes.
#[derive(Debug, Default)]
pub struct Symbols(SymbolsEngine);

impl Symbols {
    /// Borrows the internal engine for read access inside the crate.
    #[inline]
    pub(crate) const fn engine(&self) -> &SymbolsEngine {
        &self.0
    }

    /// Borrows the internal engine mutably inside the crate.
    #[inline]
    pub(crate) const fn engine_mut(&mut self) -> &mut SymbolsEngine {
        &mut self.0
    }

    /// Wraps a constructed engine inside `Symbols` for crate tests.
    #[cfg(test)]
    #[inline]
    pub(crate) const fn from_engine(engine: SymbolsEngine) -> Self {
        Self(engine)
    }
}

/// One 64-bit note word stored in per-file reader notes or word-stream codecs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct NoteWord(u64);

impl From<u64> for NoteWord {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<NoteWord> for u64 {
    #[inline]
    fn from(word: NoteWord) -> Self {
        word.0
    }
}

impl From<CellWord> for NoteWord {
    #[inline]
    fn from(word: CellWord) -> Self {
        Self(u64::from(word))
    }
}

/// Per-file reader notes kept alongside the file's symbols and cleared with them.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    /// One note word per symbol index where a reader recorded a note.
    pub indexed: Vec<NameNote>,
    /// Ordered words noted by readers for the current file.
    pub listed: Vec<NoteWord>,
}

/// Immutable byte owner for each interned symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SymbolStorage {
    /// Offsets address the file's borrowed source bytes.
    Source,
    /// Offsets address the symbol table's derived byte buffer.
    Derived,
}

/// Internal storage of one file's interned symbols, notes, vocabulary cache, and name places.
#[derive(Debug, Default)]
pub(crate) struct SymbolsEngine {
    /// Starting byte offset of each symbol within its owning buffer.
    pub start: Vec<Offset>,
    /// Exclusive ending byte offset of each symbol within its owning buffer.
    pub end: Vec<Offset>,
    /// Non-cryptographic hash of each symbol's byte spelling.
    pub hash: Vec<TextHash>,
    /// Open-addressed index mapping spelling hashes to symbol handles.
    pub index: HashTable<Symbol>,
    /// Buffer owner for each symbol; source and derived entries may interleave.
    pub storage: Vec<SymbolStorage>,
    /// Owned byte arena for derived symbol spellings.
    pub derived: Bytes,
    /// Per-file notes attached to symbols or listed as words.
    pub notes: Notes,
    /// Cached symbols indexed by language kind number; `NO_SYMBOL` until populated.
    pub vocabulary: Vec<Symbol>,
    /// Places of names exported from the file.
    pub places: Vec<NamePlace>,
}
