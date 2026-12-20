//! Description data and conversions.
use crate::terms::types::Vocabulary;
use ryo_table::table::types::{CellKind, ColumnName};

/// Host kind in the description contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HostKind {
    /// Its rows are read for one file at a time.
    File,
    /// A whole number.
    Number,
    /// A token's text as the file's word (its decoded text when it has one); nothing for a node.
    Text,
}

/// Field word in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldWord(String);

impl From<String> for FieldWord {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<FieldWord> for String {
    fn from(value: FieldWord) -> Self {
        value.0
    }
}
impl AsRef<str> for FieldWord {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Fixed name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FixedName(String);

impl From<String> for FixedName {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<FixedName> for String {
    fn from(value: FixedName) -> Self {
        value.0
    }
}
impl AsRef<str> for FixedName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Host column name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HostColumnName(String);

impl From<String> for HostColumnName {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<HostColumnName> for String {
    fn from(value: HostColumnName) -> Self {
        value.0
    }
}
impl AsRef<str> for HostColumnName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Host relation name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HostRelationName(String);

impl From<String> for HostRelationName {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<HostRelationName> for String {
    fn from(value: HostRelationName) -> Self {
        value.0
    }
}
impl AsRef<str> for HostRelationName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Hosted column in the description contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostedColumn {
    /// Name supplied by the host.
    pub name: HostColumnName,
    /// Storage kind of the hosted column.
    pub kind: HostKind,
}

/// Hosted relation in the description contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostedRelation {
    /// Name supplied by the host.
    pub name: HostRelationName,
    /// Columns in the order supplied by the host.
    pub columns: Vec<HostedColumn>,
}

/// Kind vocabularies in the description contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindVocabularies(pub Vec<KindVocabulary>);

/// Kind vocabulary in the description contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindVocabulary {
    /// Language that owns these spellings.
    pub language: LanguageName,
    /// Node kinds recognized by this language.
    pub kinds: Vec<KindWord>,
    /// Field names recognized by the language.
    pub fields: Vec<FieldWord>,
    /// Names with a fixed vocabulary entry.
    pub fixed: Vec<FixedName>,
}

/// Kind word in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KindWord(String);

impl From<String> for KindWord {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<KindWord> for String {
    fn from(value: KindWord) -> Self {
        value.0
    }
}
impl AsRef<str> for KindWord {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Language name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LanguageName(String);

impl From<String> for LanguageName {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<LanguageName> for String {
    fn from(value: LanguageName) -> Self {
        value.0
    }
}
impl AsRef<str> for LanguageName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Relation name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelationName(String);

impl From<String> for RelationName {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<RelationName> for String {
    fn from(value: RelationName) -> Self {
        value.0
    }
}
impl AsRef<str> for RelationName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// An owned column declaration with its vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDescription {
    /// Column name.
    pub name: ColumnName,
    /// Storage cell kind.
    pub kind: CellKind,
    /// Whether the declared column admits only a closed block of words.
    pub words: Vocabulary,
}

/// Ordered column declarations resolved with their vocabularies.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnDescriptions(pub Vec<ColumnDescription>);

impl core::ops::Deref for ColumnDescriptions {
    type Target = Vec<ColumnDescription>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ColumnDescriptions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ColumnDescription>> for ColumnDescriptions {
    fn from(value: Vec<ColumnDescription>) -> Self {
        Self(value)
    }
}

impl From<ColumnDescriptions> for Vec<ColumnDescription> {
    fn from(value: ColumnDescriptions) -> Self {
        value.0
    }
}

impl AsRef<[ColumnDescription]> for ColumnDescriptions {
    fn as_ref(&self) -> &[ColumnDescription] {
        &self.0
    }
}

impl PartialEq<Vec<ColumnDescription>> for ColumnDescriptions {
    fn eq(&self, other: &Vec<ColumnDescription>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[ColumnDescription; N]> for ColumnDescriptions {
    fn eq(&self, other: &[ColumnDescription; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ColumnDescriptions {
    type Item = ColumnDescription;
    type IntoIter = std::vec::IntoIter<ColumnDescription>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ColumnDescriptions {
    type Item = &'a ColumnDescription;
    type IntoIter = std::slice::Iter<'a, ColumnDescription>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Ordered projection of a schema's complete field descriptions.
#[derive(strum::IntoStaticStr)]
pub(super) enum DescriptionPoint {
    /// Resolve spelling, kind and vocabulary for every column.
    #[strum(serialize = "relations.description.columns")]
    Columns,
}
