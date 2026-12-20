//! Plain data types for request admission, host relations, parameters, and observation bindings.
use super::constants::{FLAG_LOWERED_TEXT, FLAG_RAISED_TEXT};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use instrumentation::PointName;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::ContextObservation;
use ryo_relations::description::types::{
    HostKind, HostRelationName, HostedColumn, HostedRelation, LanguageName,
};
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::ColumnName;
use std::collections::BTreeMap;
use std::vec::IntoIter as VecIntoIter;

/// Validated host relation declarations returned in input order by
/// [`super::interface::AdmitServicePort::validate_host_relations`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ValidatedHostRelations(pub Vec<HostedRelation>);

impl Deref for ValidatedHostRelations {
    type Target = Vec<HostedRelation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ValidatedHostRelations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<HostedRelation>> for ValidatedHostRelations {
    fn from(value: Vec<HostedRelation>) -> Self {
        Self(value)
    }
}

impl From<ValidatedHostRelations> for Vec<HostedRelation> {
    fn from(value: ValidatedHostRelations) -> Self {
        value.0
    }
}

impl IntoIterator for ValidatedHostRelations {
    type Item = HostedRelation;
    type IntoIter = VecIntoIter<HostedRelation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ValidatedHostRelations {
    type Item = &'a HostedRelation;
    type IntoIter = SliceIter<'a, HostedRelation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Compatible load groups returned in first-occurrence order by
/// [`super::interface::AdmitServicePort::partition_compatible_groups`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CompatibleGroups(pub Vec<CompatibleGroup>);

impl Deref for CompatibleGroups {
    type Target = Vec<CompatibleGroup>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for CompatibleGroups {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<CompatibleGroup>> for CompatibleGroups {
    fn from(value: Vec<CompatibleGroup>) -> Self {
        Self(value)
    }
}

impl From<CompatibleGroups> for Vec<CompatibleGroup> {
    fn from(value: CompatibleGroups) -> Self {
        value.0
    }
}

impl IntoIterator for CompatibleGroups {
    type Item = CompatibleGroup;
    type IntoIter = VecIntoIter<CompatibleGroup>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a CompatibleGroups {
    type Item = &'a CompatibleGroup;
    type IntoIter = SliceIter<'a, CompatibleGroup>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Resolved observation bindings for one consumer rule.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RuleObservations(pub Vec<ContextObservation>);

impl Deref for RuleObservations {
    type Target = Vec<ContextObservation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for RuleObservations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ContextObservation>> for RuleObservations {
    fn from(value: Vec<ContextObservation>) -> Self {
        Self(value)
    }
}

impl From<RuleObservations> for Vec<ContextObservation> {
    fn from(value: RuleObservations) -> Self {
        value.0
    }
}

impl IntoIterator for RuleObservations {
    type Item = ContextObservation;
    type IntoIter = VecIntoIter<ContextObservation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RuleObservations {
    type Item = &'a ContextObservation;
    type IntoIter = SliceIter<'a, ContextObservation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Resolved observation bindings per rule returned by
/// [`super::interface::AdmitServicePort::resolve_observations`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResolvedObservations(pub Vec<RuleObservations>);

impl Deref for ResolvedObservations {
    type Target = Vec<RuleObservations>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ResolvedObservations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<RuleObservations>> for ResolvedObservations {
    fn from(value: Vec<RuleObservations>) -> Self {
        Self(value)
    }
}

impl From<ResolvedObservations> for Vec<RuleObservations> {
    fn from(value: ResolvedObservations) -> Self {
        value.0
    }
}

impl IntoIterator for ResolvedObservations {
    type Item = RuleObservations;
    type IntoIter = VecIntoIter<RuleObservations>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ResolvedObservations {
    type Item = &'a RuleObservations;
    type IntoIter = SliceIter<'a, RuleObservations>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Owned text cell inside a caller-supplied host relation.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HostText(pub String);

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

impl Display for HostText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Signed integer cell inside a caller-supplied host relation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HostNumber(pub i64);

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

impl Display for HostNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Zero-based row ordinal within a caller-supplied host relation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HostRowNumber(pub usize);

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

impl Display for HostRowNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Boolean flag state exposed in parameter and decoded cell vocabularies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum FlagState {
    /// Raised (true).
    Raised,
    /// Lowered (false).
    Lowered,
}

impl Display for FlagState {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Raised => f.write_str(FLAG_RAISED_TEXT),
            Self::Lowered => f.write_str(FLAG_LOWERED_TEXT),
        }
    }
}

/// One typed cell in a caller-supplied [`HostRow`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum HostCell {
    /// Repository-relative file path cell.
    File(FilePath),
    /// Signed 64-bit integer cell.
    Number(HostNumber),
    /// Text symbol cell.
    Text(HostText),
}

/// One row of a caller-supplied [`HostRelation`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HostRow {
    /// Cells in declared column order.
    pub cells: Vec<HostCell>,
}

/// One caller-supplied host relation carrying its schema and rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HostRelation {
    /// Relation name referenced in queries.
    pub name: HostRelationName,
    /// Declared columns and kinds.
    pub columns: Vec<HostedColumn>,
    /// Rows conforming to `columns`.
    pub rows: Vec<HostRow>,
}

/// Which language reads a request's files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum SourceLanguage {
    /// Recognize each file's language from linked connections.
    #[default]
    Recognized,
    /// Force one linked language by name.
    Named(LanguageName),
}

/// When a query rule applies to a scanned file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum QueryApplicability {
    /// Run regardless of syntax recovery errors.
    #[default]
    Always,
    /// Run only when syntax parsed without recovery errors.
    AcceptedSyntax,
}

/// Text value passed inside a rule parameter.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ParameterText(pub String);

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

impl Display for ParameterText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Signed integer value passed inside a rule parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ParameterNumber(pub i64);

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

impl Display for ParameterNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Ordered sequence of integer parameter values.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ParameterNumbers(pub Vec<ParameterNumber>);

/// One cell inside a [`ParameterTable`] entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ParameterCell {
    /// Flag cell.
    Flag(FlagState),
    /// Signed integer cell.
    Number(ParameterNumber),
    /// Text cell.
    Text(ParameterText),
}

/// One keyed record row inside a `list<table>` parameter value.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ParameterTable {
    /// Field entries keyed by column name in deterministic order.
    pub entries: BTreeMap<ColumnName, ParameterCell>,
}

/// Typed parameter value supplied to a query rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ParameterValue {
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
pub(crate) enum ProducerSelection {
    /// All compatible rules present in the request other than the consumer itself.
    All,
    /// Explicit ordered list of producing rule identifiers.
    Named(Vec<RuleId>),
}

/// Observation input bound on a consuming query rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ObservationBinding {
    /// Written observation name consumed by the rule.
    pub name: ObservationName,
    /// Producer output name read from each producing rule.
    pub output: ObservationName,
    /// Expected column names in order.
    pub columns: Vec<ColumnName>,
    /// Producers feeding this observation.
    pub producers: ProducerSelection,
}

/// Canonical glob pattern spelling retained on an admitted rule for producer compatibility checks.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PatternSpelling(pub Box<str>);

impl From<String> for PatternSpelling {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for PatternSpelling {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Box::<str>::from(value))
    }
}

impl AsRef<str> for PatternSpelling {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

/// Zero-based runnable request slot index inside a query batch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SlotIndex(pub usize);

impl From<usize> for SlotIndex {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<SlotIndex> for usize {
    #[inline]
    fn from(value: SlotIndex) -> Self {
        value.0
    }
}

/// Owned diagnostic message carried by [`RefusalDisposition`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DiagnosticText(pub Box<str>);

impl From<String> for DiagnosticText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<DiagnosticText> for String {
    #[inline]
    fn from(value: DiagnosticText) -> Self {
        value.0.into_string()
    }
}

impl AsRef<str> for DiagnosticText {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl Display for DiagnosticText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// One column's canonical schema entry inside [`RelationSchemaEntry`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ColumnSchemaEntry {
    /// Column name.
    pub name: HostText,
    /// Declared host cell kind.
    pub kind: HostKind,
}

/// One relation's canonical schema entry inside [`HostSchemaKey`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RelationSchemaEntry {
    /// Host relation name.
    pub name: HostText,
    /// Ordered column schema entries.
    pub columns: Vec<ColumnSchemaEntry>,
}

/// One request slot paired with its validated host relation declarations for partitioning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotHosted {
    /// Zero-based batch slot index.
    pub slot: SlotIndex,
    /// Validated host relation declarations for this slot.
    pub hosted: Vec<HostedRelation>,
}

/// Whether a candidate producer rule is compatible with a consumer rule's observation contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProducerCompatibility {
    /// Producer may feed the consumer.
    Compatible,
    /// Producer violates one or more compatibility requirements.
    Incompatible,
}

/// Pure rule admission descriptor decoupled from outbound glob storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AdmittedRuleSpec {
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
    pub include_patterns: Vec<PatternSpelling>,
    /// Canonical exclude glob spellings for producer compatibility checks.
    pub exclude_patterns: Vec<PatternSpelling>,
}

/// Canonical host-declaration signature used to partition requests into compatible load groups.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HostSchemaKey {
    /// Sorted relation declarations represented by canonical schema entries.
    pub relations: Vec<RelationSchemaEntry>,
}

/// One compatible load group collecting request slots that share identical host declarations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompatibleGroup {
    /// Canonical schema key identifying this group.
    pub key: HostSchemaKey,
    /// Validated host relation declarations shared by every slot in this group.
    pub hosted: Vec<HostedRelation>,
    /// Zero-based runnable request indices assigned to this group in first-occurrence order.
    pub slots: Vec<SlotIndex>,
}

/// Resolved target language mode for a request after checking linked connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedSourceLanguage {
    /// Recognize each file's language per file.
    Recognized,
    /// Fixed linked language ordinal.
    Fixed(LanguageNumber),
}

/// Classification of a load-time [`ryo_programs::load::errors::RuleRefusal`] for error mapping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RefusalDisposition {
    /// Rule lacked a required parameter (`MissingParameter`).
    MissingParameter,
    /// Rule compared an unknown syntax kind (`Unrunnable` directly without calling `RefusalOutboundPort`).
    UnknownKind {
        /// Original diagnostic message.
        reason: DiagnosticText,
    },
    /// Rule failed lowering for another reason and should consult `RefusalOutboundPort` once.
    ConsultRefusalPort {
        /// Fallback diagnostic message if `RefusalOutboundPort` answers `Unspanned`.
        fallback: DiagnosticText,
    },
}

/// Mapping from a rule identifier to its assigned load ordinal within a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RuleOrdinalMap {
    /// Ordered rule identifiers matching ordinals `0..ids.len()`.
    pub ids: Vec<RuleId>,
    /// Reverse lookup from rule identifier to assigned ordinal.
    pub by_id: BTreeMap<RuleId, RuleOrdinal>,
}

/// Closed vocabulary for admit measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AdmitPoint {
    /// Partition pending slots by their host relation schema.
    Partition,
}

impl From<AdmitPoint> for PointName {
    fn from(value: AdmitPoint) -> Self {
        match value {
            AdmitPoint::Partition => {
                const {
                    instrumentation::point_literal(
                        super::constants::POINT_PARTITION_COMPATIBLE_GROUPS,
                    )
                }
            }
        }
    }
}
