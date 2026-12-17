//! Data types for per-file symbol storage, place lookups, and decoded symbol text.

use crate::author::types::{ByteSlice,Bytes, NameNote};
use hashbrown::HashTable;
use ryo_relations::{
    cells::types::{NamePlace, TextHash},
    terms::types::Symbol,
};
use ryo_table::table::types::{CellWord, NameText, Offset};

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

impl From<SymbolsEngine> for Symbols {
    #[inline]
    fn from(engine: SymbolsEngine) -> Self {
        Self(engine)
    }
}

impl AsRef<SymbolsEngine> for Symbols {
    #[inline]
    fn as_ref(&self) -> &SymbolsEngine {
        &self.0
    }
}

impl AsMut<SymbolsEngine> for Symbols {
    #[inline]
    fn as_mut(&mut self) -> &mut SymbolsEngine {
        &mut self.0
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

impl<'a> From<(ByteSlice<'a>, Offset, Offset)> for SymbolText<'a> {
    fn from((source, start, end): (ByteSlice<'a>, Offset, Offset)) -> Self {
        let source = <&[u8]>::from(source);
        let (Ok(from), Ok(to)) = (
            usize::try_from(u32::from(start)),
            usize::try_from(u32::from(end)),
        ) else {
            return SymbolText::NoBytes;
        };
        match source.get(from..to).map(std::str::from_utf8) {
            Some(Ok(spelling)) => SymbolText::Text(NameText::from(spelling)),
            Some(Err(_)) => SymbolText::NotUtf8,
            None => SymbolText::NoBytes,
        }
    }
}
impl<'a> From<SymbolText<'a>> for NameText<'a> {
    fn from(source: SymbolText<'a>) -> Self {
        match source {
            SymbolText::Text(spelling) => spelling,
            SymbolText::NoBytes | SymbolText::NotUtf8 => NameText::default(),
        }
    }
}
