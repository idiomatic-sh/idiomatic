//! Terms data and conversions.

pub use super::collections::vocabularies::declaration_kind::item::{
    DeclarationKind, DeclarationKindIter,
};
pub use super::collections::vocabularies::dependency_kind::item::{
    DependencyKind, DependencyKindIter,
};
pub use super::collections::vocabularies::dependency_origin::item::{
    DependencyOrigin, DependencyOriginIter,
};
pub use super::collections::vocabularies::mapping_kind::item::{MappingKind, MappingKindIter};
pub use super::collections::vocabularies::parameter_kind::item::{
    ParameterKind, ParameterKindIter,
};
pub use super::collections::vocabularies::value_kind::item::{ValueKind, ValueKindIter};

/// Stored numeric identity of a symbol.
type SymbolBits = u32;
/// Stored representation of the public unknown-reason identifier.
type ReasonNumber = u8;
/// Little-endian bytes of a symbol identity.
pub(super) type SymbolBytes = [u8; 4];
/// Single-byte reason identity in its wire representation.
pub(super) type ReasonBytes = [u8; 1];
/// UTF-8 bytes of a fixed reason supplied by a language.
pub(super) type ReasonTextBytes<const N: usize> = [u8; N];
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
    Word(ryo_table::NameText<'static>),
}

/// The words a column of a catalog relation can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocabulary {
    /// Any name a file wrote, or any number.
    Open,
    /// One of a closed set of words, which the block says.
    Closed(WordBlock),
}

pub use super::collections::vocabularies::interface::WordBlock;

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
pub struct ReasonName(&'static str);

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
/// Attach the checked reason name representation.
pub(super) const fn wrap_reason_name(value: ReasonSpelling) -> ReasonName {
    ReasonName(value)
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
pub struct UnknownReason(u8);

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
/// Attach the checked unknown reason representation.
pub(super) const fn wrap_unknown_reason(value: ReasonNumber) -> UnknownReason {
    UnknownReason(value)
}

/// Declared term in the terms contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclaredTerm {
    /// The symbol that a language writes for this word.
    pub symbol: Symbol,
    /// Public spelling of this entry.
    pub text: ryo_table::NameText<'static>,
}

/// A name, interned once: the same text is the same symbol everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(u32);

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
/// Attach the checked symbol representation.
pub(super) const fn wrap_symbol(value: SymbolBits) -> Symbol {
    Symbol(value)
}

/// Projection of a closed vocabulary requested by a query.
#[derive(strum::IntoStaticStr)]
pub(in crate::terms) enum VocabularyPoint {
    /// Dispatch and collect a complete, ordered set of words.
    #[strum(serialize = "relations.terms.words")]
    Words,
    /// Enumerate `DeclarationKind` spellings.
    #[strum(serialize = "relations.words.declaration")]
    Declaration,
    /// Enumerate `ParameterKind` spellings.
    #[strum(serialize = "relations.words.parameter")]
    Parameter,
    /// Enumerate `ValueKind` spellings.
    #[strum(serialize = "relations.words.value")]
    Value,
    /// Enumerate `MappingKind` spellings.
    #[strum(serialize = "relations.words.mapping")]
    Mapping,
    /// Enumerate `DependencyKind` spellings.
    #[strum(serialize = "relations.words.dependency")]
    Dependency,
    /// Enumerate `DependencyOrigin` spellings.
    #[strum(serialize = "relations.words.origin")]
    Origin,
}
