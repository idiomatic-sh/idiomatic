//! Plain data types for request admission, host relations, parameters, and observation bindings.

use core::fmt;
use ryo_operators::{ParameterName, RuleOrdinal};
use ryo_plan::RuleId;
use ryo_relations::{HostKind, HostRelationName, HostedColumn, HostedRelation, LanguageName};
use ryo_ryoql::{ObservationName, RyoQlQuery};
use ryo_table::ColumnName;
use std::collections::BTreeMap;

/// Owned text cell inside a caller-supplied host relation.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostText(pub String);

impl From<String> for HostText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for HostText {
    #[inline]
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<HostText> for String {
    #[inline]
    fn from(value: HostText) -> Self {
        value.0
    }
}

impl AsRef<str> for HostText {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for HostText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

/// Signed integer cell inside a caller-supplied host relation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostNumber(pub i64);

impl From<i64> for HostNumber {
    #[inline]
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<HostNumber> for i64 {
    #[inline]
    fn from(value: HostNumber) -> Self {
        value.0
    }
}

impl fmt::Display for HostNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Zero-based row ordinal within a caller-supplied host relation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostRowNumber(pub usize);

impl From<usize> for HostRowNumber {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<HostRowNumber> for usize {
    #[inline]
    fn from(value: HostRowNumber) -> Self {
        value.0
    }
}

impl fmt::Display for HostRowNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Boolean flag state exposed in parameter and decoded cell vocabularies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlagState {
    /// Raised (true).
    Raised,
    /// Lowered (false).
    Lowered,
}

impl fmt::Display for FlagState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Raised => f.write_str("true"),
            Self::Lowered => f.write_str("false"),
        }
    }
}

/// One typed cell in a caller-supplied [`HostRow`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostCell {
    /// Repository-relative file path cell.
    File(ryo_language::FilePath),
    /// Signed 64-bit integer cell.
    Number(HostNumber),
    /// Text symbol cell.
    Text(HostText),
}

/// One row of a caller-supplied [`HostRelation`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostRow {
    /// Cells in declared column order.
    pub cells: Vec<HostCell>,
}

/// One caller-supplied host relation carrying its schema and rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostRelation {
    /// Relation name referenced in queries.
    pub name: HostRelationName,
    /// Declared columns and kinds.
    pub columns: Vec<HostedColumn>,
    /// Rows conforming to `columns`.
    pub rows: Vec<HostRow>,
}

/// Which language reads a request's files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceLanguage {
    /// Recognize each file's language from linked connections.
    #[default]
    Recognized,
    /// Force one linked language by name.
    Named(LanguageName),
}

/// When a query rule applies to a scanned file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryApplicability {
    /// Run regardless of syntax recovery errors.
    #[default]
    Always,
    /// Run only when syntax parsed without recovery errors.
    AcceptedSyntax,
}

/// Text value passed inside a rule parameter.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterText(pub String);

impl From<String> for ParameterText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ParameterText {
    #[inline]
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<ParameterText> for String {
    #[inline]
    fn from(value: ParameterText) -> Self {
        value.0
    }
}

impl AsRef<str> for ParameterText {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for ParameterText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

/// Signed integer value passed inside a rule parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterNumber(pub i64);

impl From<i64> for ParameterNumber {
    #[inline]
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<ParameterNumber> for i64 {
    #[inline]
    fn from(value: ParameterNumber) -> Self {
        value.0
    }
}

impl fmt::Display for ParameterNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Ordered sequence of integer parameter values.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterNumbers(pub Vec<ParameterNumber>);

/// One cell inside a [`ParameterTable`] entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParameterCell {
    /// Flag cell.
    Flag(FlagState),
    /// Signed integer cell.
    Number(ParameterNumber),
    /// Text cell.
    Text(ParameterText),
}

/// One keyed record row inside a `list<table>` parameter value.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterTable {
    /// Field entries keyed by column name in deterministic order.
    pub entries: BTreeMap<ColumnName, ParameterCell>,
}

/// Typed parameter value supplied to a query rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParameterValue {
    /// Boolean flag.
    Flag(FlagState),
    /// Signed integer.
    Number(ParameterNumber),
    /// Single text spelling.
    Text(ParameterText),
    /// List or set of integers.
    Numbers(ParameterNumbers),
    /// List or set of text spellings.
    Texts(Vec<ParameterText>),
    /// Ordered sequence of text sets.
    TextSets(Vec<Vec<ParameterText>>),
    /// Ordered sequence of structured parameter tables.
    Tables(Vec<ParameterTable>),
}

/// Which producing rules feed an [`ObservationBinding`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProducerSelection {
    /// All compatible rules present in the request other than the consumer itself.
    All,
    /// Explicit ordered list of producing rule identifiers.
    Named(Vec<RuleId>),
}

/// Observation input bound on a consuming query rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservationBinding {
    /// Written observation name consumed by the rule.
    pub name: ObservationName,
    /// Expected column names in order.
    pub columns: Vec<ColumnName>,
    /// Producers feeding this observation.
    pub producers: ProducerSelection,
}

/// Pure rule admission descriptor decoupled from outbound glob storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedRuleSpec {
    /// Rule identifier.
    pub id: RuleId,
    /// Bundled RyoQL query.
    pub query: RyoQlQuery,
    /// Syntax applicability gate.
    pub applicability: QueryApplicability,
    /// Bound parameter values.
    pub parameters: BTreeMap<ParameterName, ParameterValue>,
    /// Declared observation inputs.
    pub observations: Vec<ObservationBinding>,
    /// Canonical include glob spellings for producer compatibility checks.
    pub include_patterns: Vec<String>,
    /// Canonical exclude glob spellings for producer compatibility checks.
    pub exclude_patterns: Vec<String>,
}

/// Canonical host-declaration signature used to partition requests into compatible load groups.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostSchemaKey {
    /// Sorted relation declarations represented by `(relation_name, [(col_name, kind)])`.
    pub relations: Vec<(String, Vec<(String, HostKind)>)>,
}

/// One compatible load group collecting request slots that share identical host declarations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompatibleGroup {
    /// Canonical schema key identifying this group.
    pub key: HostSchemaKey,
    /// Validated host relation declarations shared by every slot in this group.
    pub hosted: Vec<HostedRelation>,
    /// Zero-based runnable request indices assigned to this group in first-occurrence order.
    pub slots: Vec<usize>,
}

/// Resolved target language mode for a request after checking linked connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedSourceLanguage {
    /// Recognize each file's language per file.
    Recognized,
    /// Fixed linked language ordinal.
    Fixed(ryo_language::LanguageNumber),
}

/// Classification of a load-time [`ryo_programs::RuleRefusal`] for error mapping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalDisposition {
    /// Rule lacked a required parameter (`MissingParameter`).
    MissingParameter,
    /// Rule compared an unknown syntax kind (`Unrunnable` directly without calling `RefusalPort`).
    UnknownKind {
        /// Original diagnostic message.
        reason: String,
    },
    /// Rule failed lowering for another reason and should consult `RefusalPort` once.
    ConsultRefusalPort {
        /// Fallback diagnostic message if `RefusalPort` answers `Unspanned`.
        fallback: String,
    },
}

/// Mapping from a rule identifier to its assigned load ordinal within a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleOrdinalMap {
    /// Ordered rule identifiers matching ordinals `0..ids.len()`.
    pub ids: Vec<RuleId>,
    /// Reverse lookup from rule identifier to assigned ordinal.
    pub by_id: BTreeMap<RuleId, RuleOrdinal>,
}
