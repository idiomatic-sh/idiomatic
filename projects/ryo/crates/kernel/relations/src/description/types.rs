//! Description data and conversions.
mod capabilities;
mod flow;

pub use self::capabilities::{
    FieldMultiplicity, MultiValuedFields, PropertySupport, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxPropertyMask,
};
pub use self::flow::{FlowOperator, UnknownFlowOperator};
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

/// Production position in the language kind table.
type GrammarIndex = u16;

/// Grammar bounds in vocabulary order. Both sets include lexical kinds.
/// A production without a declaration permits every kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrammarClosure {
    /// Root production index.
    pub root: GrammarIndex,
    /// Possible immediate children.
    pub children: Vec<GrammarIndex>,
    /// Possible proper descendants, including immediate children.
    pub descendants: Vec<GrammarIndex>,
}

/// Kind vocabulary in the description contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindVocabulary {
    /// Static production bounds supplied by the grammar.
    pub grammar: Vec<GrammarClosure>,
    /// Grammar productions that span an entire file.
    pub roots: Vec<KindWord>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDescriptions(pub Vec<ColumnDescription>);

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

/// Ordered projection of a schema's complete field descriptions.
#[derive(strum::IntoStaticStr)]
pub(super) enum DescriptionPoint {
    /// Resolve spelling, kind and vocabulary for every column.
    #[strum(serialize = "relations.description.columns")]
    Columns,
}

/// One catalog property requested on an already bound source range.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, strum::EnumCount, strum::EnumIter,
)]
pub enum SyntaxProperty {
    /// Shape independent of source positions.
    ExpressionKey,
    /// Whether evaluation is free of side effects.
    ExpressionPure,
    /// Integer base.
    NumericRadix,
    /// Exact integer magnitude.
    NumericValue,
    /// Original digits, including separators.
    NumericDigits,
    /// Type suffix.
    NumericSuffix,
    /// Floating-point form.
    NumericFloat,
    /// Inclusive lower bound of an integer or range.
    RangeStart,
    /// Sortable key for a signed numeric constant.
    NumericOrder,
    /// Inclusive upper bound of an integer or range.
    RangeEnd,
    /// Static spelling of a name or constant key.
    StaticName,
    /// Import-resolved dotted or path-qualified symbol name (e.g. `asyncio.timeout`, `std::mem::drop`).
    QualifiedName,
    /// Whether the value preserves the significant digits of the source literal.
    NumericExact,
    /// Decoded string content.
    StringDecoded,
    /// Raw literal form.
    StringRaw,
    /// Escapes in the literal.
    StringEscaped,
    /// Name of an annotation.
    DecorationTarget,
    /// Source arguments of an annotation.
    DecorationArguments,
    /// Individual decoration keys, with their original source ranges.
    DecorationItem,
    /// Declaration start of the resolved symbol.
    BindingId,
    /// Declaration category.
    BindingKind,
    /// Resolution state of a reference.
    BindingState,
    /// Read or write access at this occurrence.
    BindingAccess,
    /// Number of reads of this symbol.
    BindingReads,
    /// Number of writes to this symbol.
    BindingWrites,
    /// Lexical scope identity.
    ScopeId,
    /// Whether control can reach the block.
    FlowReachable,
    /// Whether the block exits implicitly.
    FlowImplicitReturn,
    /// Parse outcome of a pattern literal.
    PatternStatus,
    /// Flags of a pattern literal.
    PatternFlags,
    /// Character leaves of a pattern with source ranges.
    PatternCharacter,
    /// Character classes of a pattern with source ranges.
    PatternClass,
    /// Number of stable initializer steps to a target.
    BindingDepth,
    /// Number of reads in value position.
    BindingValueReads,
    /// File locations of the declarations of a symbol.
    BindingDeclaration,
    /// Path query scoped to a control flow region.
    FlowPath,
    /// Adjacent character sequences in a bracket expression.
    PatternSequence,
    /// Parser diagnostic ranges for a pattern or its flags.
    PatternIssue,
    /// Backreferences and their relation to the capture.
    PatternReference,
    /// Stable target of an unreassigned declaration.
    BindingTarget,
    /// Canonical runtime-value equality key for a pure compile-time constant expression.
    ConstantKey,
}

/// Suppression mechanisms shared by structural plans and providers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SuppressionKind {
    /// Scoped directives attached to syntax.
    Attributes,
}
