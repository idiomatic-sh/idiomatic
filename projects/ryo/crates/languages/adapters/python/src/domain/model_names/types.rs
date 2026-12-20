//! The types of the model's `names` part: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::qualification::types::Version;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Symbol;
use ryo_language::author::types::FixedWord;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash};

/// A name of the file: equal texts have equal codes, in the order the names are first met.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NameCode(pub u32);

impl From<NameCode> for usize {
    fn from(code: NameCode) -> Self {
        Self::try_from(code.0).unwrap_or(Self::MAX)
    }
}

/// The hash of a name's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NameHash(pub u64);

/// One slot of the name table: the place of an entry plus one, or zero when the slot is free.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NameSlot(pub u32);

/// The texts of every name of the file, one after another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NameTexts(pub String);

/// One name of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NameEntry {
    /// Where its text starts in the table's texts.
    pub start: Offset,
    /// The byte after its text.
    pub end: Offset,
    /// The hash of its text.
    pub hash: NameHash,
    /// The language version whose builtins first have the name, when they have it.
    pub builtin: Option<Version>,
}

/// The names of one file: cleared between files, never reallocated.
#[derive(Clone, Debug, Default)]
pub(crate) struct NameTable {
    /// The texts.
    pub texts: NameTexts,
    /// One entry per name, by code.
    pub entries: Vec<NameEntry>,
    /// The open-addressed slots, a power of two of them.
    pub slots: Vec<NameSlot>,
}

/// The word of each name of the file that a filler has written so far, by the name's code.
#[derive(Clone, Debug, Default)]
pub(crate) struct NameWords(pub Vec<Option<Symbol>>);

/// A fixed text of the vocabulary: two uses of the same text map to one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextPlace(pub NameText<'static>);

/// The fixed names of the run as a worker's fillers write them: each by its handle, which is the same word in every file of the
/// run, so nothing here is forgotten with a file.
#[derive(Clone, Debug, Default)]
pub(crate) struct FixedWords {
    /// The language's fixed names, by place: what its vocabulary states for the run. A worker's walk is born with them; a view
    /// made without them holds none, and its fillers write every text as a word of the file.
    pub declared: Vec<NameText<'static>>,
    /// The handle of each text a filler has written so far; none for a text that is no fixed name of the run.
    pub held: HashMap<TextPlace, Option<FixedWord>, BuildHasherDefault<KeyHasher>>,
}

/// The text of a dotted name being written for one row.
#[derive(Clone, Debug, Default)]
pub(crate) struct DottedText(pub String);

/// The words the fillers have written: kept from one filler to the next.
#[derive(Clone, Debug, Default)]
pub(crate) struct FactWords {
    /// The words of the names of the file in hand: forgotten with the file.
    pub names: NameWords,
    /// The handles of the vocabulary's fixed texts: kept for the run.
    pub fixed: FixedWords,
    /// The dotted name a fill of one key writes: kept so that such a fill allocates none.
    pub path: DottedText,
}

/// The hasher of the model's keyed tables: the keys are a few small numbers, mixed one multiply each.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct KeyHasher(pub u64);

/// Outcome of reading a name code's spelling from the file's name table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameSpelling<'a> {
    /// The name code resolves to this spelling.
    Text(NameText<'a>),
    /// The name code carries no spelling (absent or wildcard).
    Unnamed,
}

impl<'a> From<Option<NameText<'a>>> for NameSpelling<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        match value {
            Some(text) => Self::Text(text),
            None => Self::Unnamed,
        }
    }
}

impl<'a> From<NameSpelling<'a>> for Option<NameText<'a>> {
    fn from(value: NameSpelling<'a>) -> Self {
        match value {
            NameSpelling::Text(text) => Some(text),
            NameSpelling::Unnamed => None,
        }
    }
}

/// Outcome of checking whether a name code belongs to Python's builtins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltinVersion {
    /// Present in Python builtins starting at this version.
    Introduced(Version),
    /// Not a Python builtin name.
    NotBuiltin,
}

impl From<Option<Version>> for BuiltinVersion {
    fn from(value: Option<Version>) -> Self {
        match value {
            Some(version) => Self::Introduced(version),
            None => Self::NotBuiltin,
        }
    }
}

impl From<BuiltinVersion> for Option<Version> {
    fn from(value: BuiltinVersion) -> Self {
        match value {
            BuiltinVersion::Introduced(version) => Some(version),
            BuiltinVersion::NotBuiltin => None,
        }
    }
}

/// Outcome of looking up an existing spelling in the file's name table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundName {
    /// The spelling exists in the table with this code.
    Code(NameCode),
    /// The spelling is not present in the table.
    Missing,
}

impl From<Option<NameCode>> for FoundName {
    fn from(value: Option<NameCode>) -> Self {
        match value {
            Some(code) => Self::Code(code),
            None => Self::Missing,
        }
    }
}

impl From<FoundName> for Option<NameCode> {
    fn from(value: FoundName) -> Self {
        match value {
            FoundName::Code(code) => Some(code),
            FoundName::Missing => None,
        }
    }
}
