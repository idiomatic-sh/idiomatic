//! Data types for per-file symbol storage, place lookups, and decoded symbol text.

use crate::author::types::{Bytes, NameNote};
use hashbrown::HashTable;
use ryo_relations::{
    cells::types::{NamePlace, TextHash},
    terms::types::Symbol,
};
use ryo_table::table::types::{Count, NameText, Offset};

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
#[derive(Debug)]
pub struct Symbols(pub(crate) SymbolsEngine);

impl Symbols {
    /// Create an empty per-file symbol table.
    #[must_use]
    pub const fn empty() -> Self {
        Self(SymbolsEngine::empty())
    }
}

/// One 64-bit note word stored in per-file reader notes or word-stream codecs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct NoteWord(pub(super) u64);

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

/// Per-file reader notes kept alongside the file's symbols and cleared with them.
#[derive(Debug)]
pub(crate) struct Notes {
    /// One note word per symbol index where a reader recorded a note.
    pub indexed: Vec<NameNote>,
    /// Ordered words noted by readers for the current file.
    pub listed: Vec<NoteWord>,
}

impl Notes {
    /// Create empty per-file reader notes.
    pub(crate) const fn empty() -> Self {
        Self {
            indexed: Vec::new(),
            listed: Vec::new(),
        }
    }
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
#[derive(Debug)]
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
    /// Bytes before this boundary already belong to published symbols.
    pub committed: Count,
    /// Per-file notes attached to symbols or listed as words.
    pub notes: Notes,
    /// Cached symbols indexed by language kind number; `NO_SYMBOL` until populated.
    pub vocabulary: Vec<Symbol>,
    /// Places of names exported from the file.
    pub places: Vec<NamePlace>,
}

impl SymbolsEngine {
    /// Create empty symbol-table storage.
    pub(crate) const fn empty() -> Self {
        Self {
            start: Vec::new(),
            end: Vec::new(),
            hash: Vec::new(),
            index: HashTable::new(),
            storage: Vec::new(),
            derived: Bytes::empty(),
            committed: Count::ZERO,
            notes: Notes::empty(),
            vocabulary: Vec::new(),
            places: Vec::new(),
        }
    }
}
