//! Terms data and conversions.

use ryo_table::table::types::NameText;

/// Where each closed set's words begin among the numbers a name can have: a word is a name that
/// no file has to write down, so it is found by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WordBlock {
    /// The words of `DeclarationKind`.
    Declaration,
    /// A name a callable binds to an argument or to a result.
    Parameter,
    /// The words of `ValueKind`.
    Value,
    /// The words of `MappingKind`.
    Mapping,
    /// The words of `DependencyKind`.
    Dependency,
    /// The reasons a language declares for a value it cannot resolve statically, by their place in its list.
    Unknown,
    /// The words of `DependencyOrigin`.
    Origin,
}

declaration_kind_words!(vocabulary_type);
dependency_kind_words!(vocabulary_type);
dependency_origin_words!(vocabulary_type);
mapping_kind_words!(vocabulary_type);
parameter_kind_words!(vocabulary_type);
value_kind_words!(vocabulary_type);

/// Stored numeric identity of a symbol.
type SymbolBits = u32;
/// Stored representation of the public unknown-reason identifier.
type ReasonNumber = u8;
/// A statically declared spelling of a reason.
pub(super) type ReasonSpelling = &'static str;

/// Why a language does not answer a relation: a reason the engine can list, not a sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AbsenceCause {
    /// The language has no such construct.
    NoSuchConstruct,
    /// The language is a format of data, which has no such construct of code.
    NotCode,
    /// The language is a language of code, which has no keyed documents.
    NotAKeyedDocument,
    /// The language is not a language of documents, which have no prose.
    NotADocument,
    /// The language has the construct and has not written the reader of it yet: a stage of a language being written, never an answer a
    /// finished language gives for a construct it has.
    NotYetRead,
    /// The language has no project manifests.
    NoManifests,
}

/// Whether a dependency is needed only when asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Optionality {
    /// Required.
    Required,
    /// It is needed only when asked for.
    Optional,
}

/// Symbol meaning in the terms contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolMeaning {
    /// A name that left its file.
    Name,
    /// Unassigned.
    Unassigned,
    /// The reasons a language declares for a value it cannot resolve statically, by their place in its list.
    Unknown(UnknownReason),
    /// Word.
    Word(NameText<'static>),
}

/// The words a column of a catalog relation can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocabulary {
    /// Any name a file wrote, or any number.
    Open,
    /// One of a closed set of words, which the block says.
    Closed(WordBlock),
}

/// Whether a symbol is a word of a closed set, or a name a file wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Wordness {
    /// A word.
    Term,
    /// A name that left its file.
    Name,
}

/// What a reason for an unknown value is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReasonName(ReasonSpelling);

/// Attach the representation of a declared reason.
pub(super) const fn wrap_reason_name(value: ReasonSpelling) -> ReasonName {
    ReasonName(value)
}

impl From<&'static str> for ReasonName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl From<ReasonName> for &'static str {
    fn from(value: ReasonName) -> Self {
        value.0
    }
}
/// A reason a language declares for a value it cannot resolve statically: its number, which is unique among the languages linked
/// together (each language has a range of its own, in `docs/language-contract.md`), and its name, `wildcard-import`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnknownName {
    /// Reserved number assigned to this declared reason.
    pub reason: UnknownReason,
    /// Public spelling of this entry.
    pub text: ReasonName,
}

/// Why a language cannot say a value of a column: the number of a reason in the closed list the language declares, within the range
/// the language has of the block of reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UnknownReason(ReasonNumber);

/// Attach the representation of a declared reason.
pub(super) const fn wrap_unknown_reason(value: ReasonNumber) -> UnknownReason {
    UnknownReason(value)
}

impl From<u8> for UnknownReason {
    fn from(value: u8) -> Self {
        Self(value)
    }
}
impl From<UnknownReason> for u8 {
    fn from(value: UnknownReason) -> Self {
        value.0
    }
}
/// Declared term in the terms contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclaredTerm {
    /// The symbol that a language writes for this word.
    pub symbol: Symbol,
    /// Public spelling of this entry.
    pub text: NameText<'static>,
}

/// A name, interned once: the same text is the same symbol everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(SymbolBits);

impl From<u32> for Symbol {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<Symbol> for u32 {
    fn from(value: Symbol) -> Self {
        value.0
    }
}
/// Ordered spellings of one closed word block.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordTexts(pub Vec<NameText<'static>>);

impl core::ops::Deref for WordTexts {
    type Target = Vec<NameText<'static>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for WordTexts {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<NameText<'static>>> for WordTexts {
    fn from(value: Vec<NameText<'static>>) -> Self {
        Self(value)
    }
}

impl From<WordTexts> for Vec<NameText<'static>> {
    fn from(value: WordTexts) -> Self {
        value.0
    }
}

impl AsRef<[NameText<'static>]> for WordTexts {
    fn as_ref(&self) -> &[NameText<'static>] {
        &self.0
    }
}

impl PartialEq<Vec<NameText<'static>>> for WordTexts {
    fn eq(&self, other: &Vec<NameText<'static>>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[NameText<'static>]> for WordTexts {
    fn eq(&self, other: &[NameText<'static>]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[NameText<'static>; N]> for WordTexts {
    fn eq(&self, other: &[NameText<'static>; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for WordTexts {
    type Item = NameText<'static>;
    type IntoIter = std::vec::IntoIter<NameText<'static>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a WordTexts {
    type Item = &'a NameText<'static>;
    type IntoIter = std::slice::Iter<'a, NameText<'static>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Attach the checked symbol representation.
pub(super) const fn wrap_symbol(value: SymbolBits) -> Symbol {
    Symbol(value)
}
