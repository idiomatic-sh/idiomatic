//! Static vocabulary and language identity types.

use crate::author::types::FixedNames;
use ryo_relations::{NameRef, UnknownName};
use ryo_table::NameText;
use ryo_tree::FieldCode;

/// Which build of a language crate is linked (its package version).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LanguageBuild(String);

impl AsRef<str> for LanguageBuild {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for LanguageBuild {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<LanguageBuild> for String {
    #[inline]
    fn from(value: LanguageBuild) -> Self {
        value.0
    }
}

/// Display name of a linked language together with its build.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LinkedName(String);

impl AsRef<str> for LinkedName {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for LinkedName {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<LinkedName> for String {
    #[inline]
    fn from(value: LinkedName) -> Self {
        value.0
    }
}

/// Names of all linked languages in link order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkedNames(pub Vec<LinkedName>);

/// All unknown-name reasons declared by linked languages without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnknownReasons(pub Vec<UnknownName>);

/// Names of every grammar kind a language's file trees use, indexed by `KindBits`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkKinds(pub Vec<NameText<'static>>);

/// Names of every grammar field a language's file trees use, indexed by `FieldCode`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldNames(pub Vec<NameText<'static>>);

/// Field spellings collected from a generated grammar, ordered by its tree writer.
/// The const size is the number of distinct fields in the grammar.
#[derive(Debug)]
pub struct FieldSlots<const N: usize> {
    /// Assigned spellings in file-tree order.
    names: Vec<NameText<'static>>,
    /// First out-of-range or repeated code.
    invalid: Option<FieldCode>,
}

impl<const N: usize> FromIterator<(FieldCode, NameText<'static>)> for FieldSlots<N> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (FieldCode, NameText<'static>)>,
    {
        let mut slots = [None; N];
        for (code, name) in iter {
            let Some(slot) = slots.get_mut(usize::from(u16::from(code))) else {
                return Self {
                    names: Vec::new(),
                    invalid: Some(code),
                };
            };
            if slot.replace(name).is_some() {
                return Self {
                    names: Vec::new(),
                    invalid: Some(code),
                };
            }
        }
        Self {
            names: slots.into_iter().flatten().collect(),
            invalid: None,
        }
    }
}

impl<const N: usize> From<FieldSlots<N>> for FieldNames {
    /// Check the compiled grammar invariant after closing the provider's measurement.
    ///
    /// # Panics
    ///
    /// A compiled grammar must assign each field a distinct code in `0..N`.
    fn from(slots: FieldSlots<N>) -> Self {
        assert!(
            slots.invalid.is_none() && slots.names.len() == N,
            "field codes must be dense and unique"
        );
        Self(slots.names)
    }
}

/// Static names declared once for a language: kinds, fields, and fixed words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkVocabulary {
    /// Grammar kinds indexed by `KindBits`.
    pub kinds: WalkKinds,
    /// Grammar fields indexed by `FieldCode` (slot 0 is no field).
    pub fields: FieldNames,
    /// Fixed words indexed by `FixedWord`.
    pub fixed: FixedNames,
}

/// Directory name skipped at any depth when scanning a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkippedDirectory(pub(super) &'static str);

impl From<&'static str> for SkippedDirectory {
    #[inline]
    fn from(name: &'static str) -> Self {
        Self(name)
    }
}

impl From<SkippedDirectory> for &'static str {
    #[inline]
    fn from(directory: SkippedDirectory) -> Self {
        directory.0
    }
}

/// Canonical identity of a parser's configuration for cache reuse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParseConfigurationIdentity<'a>(pub(super) &'a str);

impl<'a> From<&'a str> for ParseConfigurationIdentity<'a> {
    #[inline]
    fn from(identity: &'a str) -> Self {
        Self(identity)
    }
}

impl<'a> From<ParseConfigurationIdentity<'a>> for &'a str {
    #[inline]
    fn from(identity: ParseConfigurationIdentity<'a>) -> Self {
        identity.0
    }
}

/// Character separating segments in a qualified spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SegmentSeparator(pub(super) char);

impl From<char> for SegmentSeparator {
    #[inline]
    fn from(separator: char) -> Self {
        Self(separator)
    }
}

impl From<SegmentSeparator> for char {
    #[inline]
    fn from(separator: SegmentSeparator) -> Self {
        separator.0
    }
}

/// How a declared column's cells correspond to source words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spelling {
    /// The whole cell text is a source word.
    Whole,
    /// The last segment after the separator is a source word.
    LastSegment(SegmentSeparator),
}

/// Classification of a candidate word by a language's identifier test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WordForm {
    /// The text is a valid identifier in the language.
    Identifier,
    /// The text is not an identifier in the language.
    NotIdentifier,
}

/// One catalog column whose cells are screened against source words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclaredColumn {
    /// Name of the catalog relation.
    pub relation: NameRef<'static>,
    /// Name of the column within the relation.
    pub column: NameRef<'static>,
    /// How the column's cell spelling maps to source words.
    pub spelling: Spelling,
}
