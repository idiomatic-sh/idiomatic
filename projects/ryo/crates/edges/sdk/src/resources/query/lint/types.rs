// ignore: idiomatic.arch/file-length - Cohesive SDK lint vocabulary: request, report, row/slot/cell, rule, parameter, and host-relation value types with their core query conversions.

//! Public SDK lint vocabulary, request/report types, and reusable `Linter` handle.

use super::super::validate::types::RyoQlQuery;
use super::constants::{COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_LINTER_LINT, POINT_LINTER_NEW};
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use instrumentation::{self, CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_language::author::types::{FilePath, GivenProjectInventory, ProjectSearchScope};
use ryo_operators::operands::types::ParameterName;
use ryo_plan::lower::schema::RuleId as CoreRuleId;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, DiskListing, ExecutableMode, FailedPort, InlineSource, ProjectInventory,
    ProjectRepository, QueryCell, QueryColumn, QueryCorpus, QueryFlag, QueryGlob, QueryHostCell,
    QueryHostRow, QueryHostTable, QueryLanguage, QueryNumber, QueryProjectAuthority,
    QueryProjectScope, QueryReport as CoreQueryReport, QueryRow, QueryRule, QuerySkipReason,
    QuerySkipped, QuerySlot, QuerySourceBody, QueryUnknown, QueryValueText, RuleApplicability,
    RuleObservation, RuleParameter, RuleParameterCell, RulePathFilter, RuleProducers, UnreadFile,
};
use ryo_relations::cells::types::NodeId;
use ryo_relations::description::types::{HostRelationName, HostedColumn, LanguageName};
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_table::table::types::{ByteSpan, ColumnName};
use ryo_tree::locate::types::Place;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Cached UTF-8 spelling of a validated [`RuleId`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct RuleIdText(Box<str>);

/// Validated rule identifier key inside a query request.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId {
    /// Underlying validated core rule identifier.
    inner: CoreRuleId,
    /// Cached string spelling for O(1) `AsRef<str>`.
    text: RuleIdText,
}

impl AsRef<str> for RuleId {
    fn as_ref(&self) -> &str {
        &self.text.0
    }
}

impl Display for RuleId {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.text.0)
    }
}

impl From<CoreRuleId> for RuleId {
    fn from(inner: CoreRuleId) -> Self {
        let text = RuleIdText(inner.to_string().into_boxed_str());
        Self { inner, text }
    }
}

impl From<RuleId> for CoreRuleId {
    fn from(id: RuleId) -> Self {
        id.inner
    }
}

/// Wire text wrapper parsed into a validated [`RuleId`] via `TryFrom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleIdSchema(pub String);

impl From<String> for RuleIdSchema {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for RuleIdSchema {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// Validated glob pattern narrowing candidate files.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Glob(pub(crate) String);

impl AsRef<str> for Glob {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for Glob {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Unchecked glob pattern text validated via `Glob::try_from`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobSchema(pub String);

impl From<String> for GlobSchema {
    fn from(pattern: String) -> Self {
        Self(pattern)
    }
}

impl From<&str> for GlobSchema {
    fn from(pattern: &str) -> Self {
        Self(pattern.to_owned())
    }
}

/// Which outbound port failed in `QueryError::Io` or `RowsError::Io`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Port {
    /// Repository file corpus port.
    Corpus,
    /// Host memory budget and usage port.
    Memory,
}

impl Display for Port {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let core_port = match self {
            Self::Corpus => FailedPort::Corpus,
            Self::Memory => FailedPort::Memory,
        };
        Display::fmt(&core_port, f)
    }
}

impl From<FailedPort> for Port {
    fn from(port: FailedPort) -> Self {
        match port {
            FailedPort::Corpus => Self::Corpus,
            FailedPort::Memory => Self::Memory,
        }
    }
}

/// Human-readable diagnostic message carried on SDK errors and unknowns.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Message(pub String);

impl From<String> for Message {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for Message {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for Message {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for Message {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Human-readable diagnostic text describing a corpus or memory read failure.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadFailure(pub String);

impl From<String> for ReadFailure {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ReadFailure {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for ReadFailure {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for ReadFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Boolean flag state carried in parameters and decoded cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlagState {
    /// Raised (true).
    Raised,
    /// Lowered (false).
    Lowered,
}

impl From<FlagState> for QueryFlag {
    fn from(flag: FlagState) -> Self {
        match flag {
            FlagState::Raised => Self::Raised,
            FlagState::Lowered => Self::Lowered,
        }
    }
}

impl From<QueryFlag> for FlagState {
    fn from(flag: QueryFlag) -> Self {
        match flag {
            QueryFlag::Raised => Self::Raised,
            QueryFlag::Lowered => Self::Lowered,
        }
    }
}

/// Decoded UTF-8 symbol or text payload carried inside [`Cell::Symbol`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellText(pub String);

impl From<String> for CellText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for CellText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for CellText {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for CellText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Signed 64-bit integer value carried inside [`Cell::Number`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellNumber(pub i64);

impl From<i64> for CellNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<CellNumber> for i64 {
    fn from(value: CellNumber) -> Self {
        value.0
    }
}

/// One decoded non-null cell value inside an emitted or tabular row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cell {
    /// Repository-relative file path.
    File(FilePath),
    /// Syntax node identity.
    Node(NodeId),
    /// Byte span in a source file.
    Span(ByteSpan),
    /// Decoded UTF-8 symbol or text value.
    Symbol(CellText),
    /// Signed 64-bit integer.
    Number(CellNumber),
    /// Boolean flag state.
    Flag(FlagState),
}

impl From<QueryCell> for Cell {
    fn from(cell: QueryCell) -> Self {
        match cell {
            QueryCell::File(path) => Self::File(path),
            QueryCell::Node(node) => Self::Node(node.id),
            QueryCell::Span(span) => Self::Span(span),
            QueryCell::Symbol(text) => Self::Symbol(CellText(text.0)),
            QueryCell::Number(num) => Self::Number(CellNumber(num.0)),
            QueryCell::Flag(flag) => Self::Flag(FlagState::from(flag)),
        }
    }
}

/// Decoded value slot: either a present [`Cell`] or absent (`Nothing`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// Present typed cell value.
    Value(Cell),
    /// Absent (null or unprojected) slot.
    #[default]
    Nothing,
}

impl From<QuerySlot> for Slot {
    fn from(slot: QuerySlot) -> Self {
        match slot {
            QuerySlot::Value(cell) => Self::Value(Cell::from(cell)),
            QuerySlot::Nothing => Self::Nothing,
        }
    }
}

/// One file path that could not be read or claimed during a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: ReadFailure,
}

impl From<UnreadFile> for Unread {
    fn from(item: UnreadFile) -> Self {
        Self {
            path: item.path,
            reason: ReadFailure::from(item.reason.0),
        }
    }
}

/// Deduplication key slots emitted on one finding row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowKey(pub Vec<Slot>);

/// One named column cell emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmittedColumn {
    /// Projected column name.
    pub name: ColumnName,
    /// Decoded cell value or [`Slot::Nothing`].
    pub value: Slot,
}

impl From<QueryColumn> for EmittedColumn {
    fn from(col: QueryColumn) -> Self {
        Self {
            name: col.name,
            value: Slot::from(col.value),
        }
    }
}

/// One decoded row emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmittedRow {
    /// Identifier of the rule that emitted this row.
    pub rule: RuleId,
    /// Decoded subject value.
    pub subject: Slot,
    /// Deduplication key among the rule's emitted rows.
    pub key: RowKey,
    /// Source coordinate (`Place::At` or `Place::Missing`).
    pub place: Place,
    /// Named projected columns in emit schema order.
    pub columns: Vec<EmittedColumn>,
}

impl From<QueryRow> for EmittedRow {
    fn from(row: QueryRow) -> Self {
        Self {
            rule: RuleId::from(row.rule_id),
            subject: Slot::from(row.subject),
            key: RowKey(row.dedup_key.into_iter().map(Slot::from).collect()),
            place: row.location,
            columns: row.values.into_iter().map(EmittedColumn::from).collect(),
        }
    }
}

/// Why a rule was skipped on a file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkipReason {
    /// Syntax recovery rejected the file under `AcceptedSyntax` applicability.
    SyntaxError,
    /// No linked language claimed the file.
    UnclaimedLanguage,
    /// Glob include/exclude selection omitted the file.
    ExcludedByGlob,
    /// Another diagnostic skip reason.
    Other(Message),
}

impl From<QuerySkipReason> for SkipReason {
    fn from(reason: QuerySkipReason) -> Self {
        match reason {
            QuerySkipReason::SyntaxError => Self::SyntaxError,
            QuerySkipReason::UnclaimedLanguage => Self::UnclaimedLanguage,
            QuerySkipReason::ExcludedByGlob => Self::ExcludedByGlob,
            QuerySkipReason::Other(detail) => Self::Other(Message::from(detail.0)),
        }
    }
}

/// One rule skipped on a specific repository file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// Identifier of the skipped rule.
    pub rule: RuleId,
    /// Repository-relative file path.
    pub path: FilePath,
    /// Reason the rule was skipped.
    pub reason: SkipReason,
}

impl From<QuerySkipped> for Skipped {
    fn from(item: QuerySkipped) -> Self {
        Self {
            rule: RuleId::from(item.rule_id),
            path: item.file,
            reason: SkipReason::from(item.cause),
        }
    }
}

/// One partial-evidence unknown reported by a rule on a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// Identifier of the rule reporting partial evidence.
    pub rule: RuleId,
    /// Repository-relative file path.
    pub path: FilePath,
    /// Explanation of the missing evidence.
    pub explanation: Message,
}

impl From<QueryUnknown> for Unknown {
    fn from(item: QueryUnknown) -> Self {
        Self {
            rule: RuleId::from(item.rule_id),
            path: item.file,
            explanation: Message::from(item.detail.0),
        }
    }
}

/// Effective executable permission state for an in-memory file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExecutablePermission {
    /// Executable bit set on POSIX.
    PosixExecutable,
    /// Executable bit cleared on POSIX.
    PosixNotExecutable,
    /// Executable state unknown.
    #[default]
    Unknown,
    /// Executable bit unsupported by host platform.
    Unsupported,
}

impl From<ExecutablePermission> for ExecutableMode {
    fn from(perm: ExecutablePermission) -> Self {
        match perm {
            ExecutablePermission::PosixExecutable => Self::PosixExecutable,
            ExecutablePermission::PosixNotExecutable => Self::PosixNotExecutable,
            ExecutablePermission::Unknown => Self::Unknown,
            ExecutablePermission::Unsupported => Self::Unsupported,
        }
    }
}

/// Owned UTF-8 source text for an in-memory file.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceText(pub String);

impl From<String> for SourceText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SourceText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// One in-memory UTF-8 source file supplied in [`Corpus::Given`] or `beside`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaseSource {
    /// Repository-relative file path.
    pub path: FilePath,
    /// UTF-8 source content.
    pub text: SourceText,
    /// Executable permission metadata.
    pub executable: ExecutablePermission,
}

impl From<CaseSource> for InlineSource {
    fn from(source: CaseSource) -> Self {
        Self {
            path: source.path,
            source: QuerySourceBody(source.text.0),
            permission: ExecutableMode::from(source.executable),
        }
    }
}

/// Explicit ordered list of repository-relative file paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathList(pub Vec<FilePath>);

impl From<Vec<FilePath>> for PathList {
    fn from(paths: Vec<FilePath>) -> Self {
        Self(paths)
    }
}

/// How an on-disk corpus lists candidate paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorpusListing {
    /// Walk the repository root.
    Walked,
    /// Restrict the corpus to an explicit list of paths.
    Listed(PathList),
}

impl From<CorpusListing> for DiskListing {
    fn from(listing: CorpusListing) -> Self {
        match listing {
            CorpusListing::Walked => Self::Walked,
            CorpusListing::Listed(paths) => Self::Listed(paths.0),
        }
    }
}

/// Where a [`QueryRequest`] draws its candidate files from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Corpus {
    /// Only the given in-memory sources (no physical disk access).
    Given(Vec<CaseSource>),
    /// Files supplied by the configured disk corpus.
    Disk(CorpusListing),
}

impl From<Corpus> for QueryCorpus {
    fn from(corpus: Corpus) -> Self {
        match corpus {
            Corpus::Given(sources) => {
                Self::Given(sources.into_iter().map(InlineSource::from).collect())
            }
            Corpus::Disk(listing) => Self::Disk(DiskListing::from(listing)),
        }
    }
}

/// Source of repository authority for closed project readers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RepositorySource {
    /// Use the active corpus adapter.
    #[default]
    FromCorpus,
    /// Consult only supplied project evidence.
    Given,
    /// Resolve physical reads against this native base directory.
    Disk(PathBuf),
}

impl From<RepositorySource> for ProjectRepository {
    fn from(source: RepositorySource) -> Self {
        match source {
            RepositorySource::FromCorpus => Self::FromCorpus,
            RepositorySource::Given => Self::Given,
            RepositorySource::Disk(path) => Self::Disk(path),
        }
    }
}

/// Source of closed-project path inventory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ClosedInventory {
    /// Use the active corpus inventory.
    #[default]
    FromCorpus,
    /// Preserve this exact immutable listing.
    Listed(PathList),
}

impl From<ClosedInventory> for ProjectInventory {
    fn from(inventory: ClosedInventory) -> Self {
        match inventory {
            ClosedInventory::FromCorpus => Self::FromCorpus,
            ClosedInventory::Listed(paths) => Self::Listed(paths.0),
        }
    }
}

/// Authority and inventory selectors for closed project readers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectAuthorityInputs {
    /// Repository root authority selector.
    pub repository: RepositorySource,
    /// Closed path inventory selector.
    pub inventory: ClosedInventory,
}

impl From<ProjectAuthorityInputs> for QueryProjectAuthority {
    fn from(inputs: ProjectAuthorityInputs) -> Self {
        Self {
            repository: ProjectRepository::from(inputs.repository),
            inventory: ProjectInventory::from(inputs.inventory),
        }
    }
}

/// Source-language selection policy for a [`QueryRequest`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SourceLanguage {
    /// Recognize each file's language from linked language providers.
    #[default]
    Recognized,
    /// Force every file through the named linked language.
    Named(LanguageName),
}

impl From<SourceLanguage> for QueryLanguage {
    fn from(lang: SourceLanguage) -> Self {
        match lang {
            SourceLanguage::Recognized => Self::Recognized,
            SourceLanguage::Named(name) => Self::Named(name),
        }
    }
}

/// Syntax-error applicability policy for a rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QueryApplicability {
    /// Run even when the parser recovered from syntax errors.
    #[default]
    Always,
    /// Skip files with syntax errors.
    AcceptedSyntax,
}

impl From<QueryApplicability> for RuleApplicability {
    fn from(app: QueryApplicability) -> Self {
        match app {
            QueryApplicability::Always => Self::Always,
            QueryApplicability::AcceptedSyntax => Self::AcceptedSyntax,
        }
    }
}

/// Text scalar bound to a rule parameter.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterText(pub String);

impl From<String> for ParameterText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ParameterText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Integer scalar bound to a rule parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterNumber(pub i64);

impl From<i64> for ParameterNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

/// Integer list bound to a rule parameter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParameterNumbers(pub Vec<ParameterNumber>);

/// One cell in a structured parameter table row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParameterCell {
    /// Text cell.
    Text(ParameterText),
    /// Signed integer cell.
    Number(ParameterNumber),
    /// Boolean flag cell.
    Flag(FlagState),
}

impl From<ParameterCell> for RuleParameterCell {
    fn from(cell: ParameterCell) -> Self {
        match cell {
            ParameterCell::Text(text) => Self::Text(QueryValueText(text.0)),
            ParameterCell::Number(num) => Self::Number(QueryNumber(num.0)),
            ParameterCell::Flag(flag) => Self::Flag(QueryFlag::from(flag)),
        }
    }
}

/// Structured parameter table row keyed by column name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParameterTable {
    /// Column name to parameter cell entries.
    pub entries: BTreeMap<ColumnName, ParameterCell>,
}

/// Value bound to a named RyoQL rule parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParameterValue {
    /// Boolean flag scalar.
    Flag(FlagState),
    /// Integer scalar.
    Number(ParameterNumber),
    /// Text scalar.
    Text(ParameterText),
    /// Integer list.
    Numbers(ParameterNumbers),
    /// Text set/list.
    Texts(Vec<ParameterText>),
    /// Ordered sequence of text sets.
    TextSets(Vec<Vec<ParameterText>>),
    /// Ordered sequence of structured parameter tables.
    Tables(Vec<ParameterTable>),
}

impl From<ParameterValue> for RuleParameter {
    fn from(value: ParameterValue) -> Self {
        match value {
            ParameterValue::Flag(flag) => Self::Flag(QueryFlag::from(flag)),
            ParameterValue::Number(num) => Self::Number(QueryNumber(num.0)),
            ParameterValue::Text(text) => Self::Text(QueryValueText(text.0)),
            ParameterValue::Numbers(nums) => {
                Self::Numbers(nums.0.into_iter().map(|num| QueryNumber(num.0)).collect())
            }
            ParameterValue::Texts(texts) => Self::Texts(
                texts
                    .into_iter()
                    .map(|text| QueryValueText(text.0))
                    .collect(),
            ),
            ParameterValue::TextSets(sets) => Self::TextSets(
                sets.into_iter()
                    .map(|set| set.into_iter().map(|text| QueryValueText(text.0)).collect())
                    .collect(),
            ),
            ParameterValue::Tables(tables) => Self::Tables(
                tables
                    .into_iter()
                    .map(|table| {
                        table
                            .entries
                            .into_iter()
                            .map(|(key, val)| (key, RuleParameterCell::from(val)))
                            .collect()
                    })
                    .collect(),
            ),
        }
    }
}

/// Which producing rules feed an [`ObservationBinding`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProducerSelection {
    /// All compatible rules present in the request other than the consumer itself.
    #[default]
    All,
    /// Explicit ordered list of producing rule identifiers.
    Named(Vec<RuleId>),
}

impl From<ProducerSelection> for RuleProducers {
    fn from(sel: ProducerSelection) -> Self {
        match sel {
            ProducerSelection::All => Self::All,
            ProducerSelection::Named(ids) => {
                Self::Named(ids.into_iter().map(CoreRuleId::from).collect())
            }
        }
    }
}

/// One observation binding declared on a [`NamedQuery`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservationBinding {
    /// Written observation name consumed by the rule.
    pub name: ObservationName,
    /// Producer output name read from each producing rule.
    pub output: ObservationName,
    /// Expected column names in order.
    pub columns: Vec<ColumnName>,
    /// Producers feeding this observation.
    pub producers: ProducerSelection,
}

impl From<ObservationBinding> for RuleObservation {
    fn from(binding: ObservationBinding) -> Self {
        Self {
            alias: binding.name,
            producer_output: binding.output,
            columns: binding.columns,
            producers: RuleProducers::from(binding.producers),
        }
    }
}

/// One named rule inside a [`QueryRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedQuery {
    /// Observation bindings active for this rule.
    pub observations: Vec<ObservationBinding>,
    /// Parsed RyoQL query text.
    pub query: RyoQlQuery,
    /// Syntax-recovery applicability policy.
    pub applicability: QueryApplicability,
    /// Bound rule parameters keyed by parameter name.
    pub parameters: BTreeMap<ParameterName, ParameterValue>,
    /// File path globs that must match.
    pub include: Vec<Glob>,
    /// File path globs that exclude files.
    pub exclude: Vec<Glob>,
}

impl From<NamedQuery> for QueryRule {
    fn from(named: NamedQuery) -> Self {
        Self {
            observations: named
                .observations
                .into_iter()
                .map(RuleObservation::from)
                .collect(),
            query: named.query.into(),
            applicability: RuleApplicability::from(named.applicability),
            parameters: named
                .parameters
                .into_iter()
                .map(|(key, val)| (key, RuleParameter::from(val)))
                .collect(),
            path_filter: RulePathFilter {
                include: named
                    .include
                    .into_iter()
                    .map(|glob| QueryGlob(glob.0))
                    .collect(),
                exclude: named
                    .exclude
                    .into_iter()
                    .map(|glob| QueryGlob(glob.0))
                    .collect(),
            },
        }
    }
}

/// Text cell in a caller-supplied host relation.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostText(pub String);

impl From<String> for HostText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for HostText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Integer cell in a caller-supplied host relation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostNumber(pub i64);

impl From<i64> for HostNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

/// One cell value in a caller-supplied host relation row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostCell {
    /// Repository file path.
    File(FilePath),
    /// Text cell.
    Text(HostText),
    /// Integer cell.
    Number(HostNumber),
}

impl From<HostCell> for QueryHostCell {
    fn from(cell: HostCell) -> Self {
        match cell {
            HostCell::File(path) => Self::File(path),
            HostCell::Text(text) => Self::Text(QueryValueText(text.0)),
            HostCell::Number(num) => Self::Number(QueryNumber(num.0)),
        }
    }
}

/// One row of a caller-supplied host relation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostRow {
    /// Cells in declared column order.
    pub cells: Vec<HostCell>,
}

impl From<HostRow> for QueryHostRow {
    fn from(row: HostRow) -> Self {
        Self {
            cells: row.cells.into_iter().map(QueryHostCell::from).collect(),
        }
    }
}

/// Caller-supplied host relation table bound to a [`QueryRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostRelation {
    /// Relation name referenced in RyoQL `from` clauses.
    pub name: HostRelationName,
    /// Column schema in row order.
    pub columns: Vec<HostedColumn>,
    /// Relation rows.
    pub rows: Vec<HostRow>,
}

impl From<HostRelation> for QueryHostTable {
    fn from(rel: HostRelation) -> Self {
        Self {
            relation: rel.name,
            schema: rel.columns,
            records: rel.rows.into_iter().map(QueryHostRow::from).collect(),
        }
    }
}

/// One query execution request over a repository corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryRequest {
    /// Independent authority and inventory for closed readers.
    pub project_inputs: ProjectAuthorityInputs,
    /// Supplied path kinds and completeness for given inventories.
    pub given_project_inventory: GivenProjectInventory,
    /// Active source language policy (`Recognized` or `Named`).
    pub source_language: SourceLanguage,
    /// Root folder that request paths are relative to.
    pub root: PathBuf,
    /// Project search scope for cross-file resolution.
    pub project_search_scope: ProjectSearchScope,
    /// Named query rules keyed by [`RuleId`].
    pub rules: BTreeMap<RuleId, NamedQuery>,
    /// Request-level path globs selecting candidate files.
    pub files: Vec<Glob>,
    /// Caller-supplied host relations and rows.
    pub hosted: Vec<HostRelation>,
    /// Source of repository files (`Given` or `Disk`).
    pub corpus: Corpus,
    /// Additional in-memory overlay files applied beside `corpus`.
    pub beside: Vec<CaseSource>,
}

impl From<QueryRequest> for BatchQueryRequest {
    fn from(req: QueryRequest) -> Self {
        Self {
            root: req.root,
            corpus: QueryCorpus::from(req.corpus),
            overlay: req.beside.into_iter().map(InlineSource::from).collect(),
            rules: req
                .rules
                .into_iter()
                .map(|(id, rule)| (CoreRuleId::from(id), QueryRule::from(rule)))
                .collect(),
            file_globs: req
                .files
                .into_iter()
                .map(|glob| QueryGlob(glob.0))
                .collect(),
            host_tables: req.hosted.into_iter().map(QueryHostTable::from).collect(),
            language: QueryLanguage::from(req.source_language),
            project: QueryProjectScope {
                authority: QueryProjectAuthority::from(req.project_inputs),
                given_inventory: req.given_project_inventory,
                search_scope: req.project_search_scope,
            },
        }
    }
}

/// Completed findings report returned for one slot of [`Linter::lint`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryReport {
    /// Emitted rows across all rules in deterministic order.
    pub rows: Vec<EmittedRow>,
    /// Files that could not be read or claimed.
    pub unread: Vec<Unread>,
    /// Partial-evidence unknowns reported by rules.
    pub unknowns: Vec<Unknown>,
    /// Rules skipped on specific files.
    pub skipped: Vec<Skipped>,
}

impl From<CoreQueryReport> for QueryReport {
    fn from(report: CoreQueryReport) -> Self {
        Self {
            rows: report.rows.into_iter().map(EmittedRow::from).collect(),
            unread: report.unread.into_iter().map(Unread::from).collect(),
            unknowns: report.unknowns.into_iter().map(Unknown::from).collect(),
            skipped: report.skipped.into_iter().map(Skipped::from).collect(),
        }
    }
}

/// Composed Ryo query executor wired once at construction and safe to share across threads.
///
/// `Linter` exposes only [`Linter::new`], [`Linter::instrumented`], and [`Linter::lint`]:
///
/// ```
/// use ryo::query::{CacheAdapter, LanguageRegistrations, Linter, WorkerPool};
///
/// let linter = Linter::new(
///     LanguageRegistrations::instrumented(instrumentation::Off),
///     WorkerPool::current_thread(instrumentation::Off),
///     CacheAdapter::off(),
/// );
/// assert!(linter.lint(Vec::new()).is_empty());
/// ```
///
/// Calling non-existent lifecycle methods such as `prepare` is refused at compile time:
///
/// ```compile_fail,E0599
/// use ryo::query::{CacheAdapter, LanguageRegistrations, Linter, WorkerPool};
///
/// let linter = Linter::new(
///     LanguageRegistrations::instrumented(instrumentation::Off),
///     WorkerPool::current_thread(instrumentation::Off),
///     CacheAdapter::off(),
/// );
/// let _ = linter.prepare();
/// ```
pub struct Linter<U> {
    /// Measured, root-dispatched query use case constructed once in `new` or `instrumented`.
    pub(crate) inner: U,
}

impl<U> Debug for Linter<U> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Linter)).finish_non_exhaustive()
    }
}

/// Drop guard guaranteeing `Instruments::leave` runs even if the wrapped query panics.
pub(super) struct LintLeaveGuard<'a, K: Instruments> {
    /// Measuring kit owning the entered span.
    pub(super) kit: &'a K,
    /// Active start token, taken once when leaving.
    pub(super) start: Option<K::Start>,
    /// Input request count.
    pub(super) rows_in: CountAmount,
    /// Output answer count (0 if unwinding due to a panic).
    pub(super) rows_out: CountAmount,
}

/// Closed instrumentation counter vocabulary emitted by SDK `Linter::lint`.
#[derive(Clone, Copy, Debug)]
enum SdkRunCount {
    /// Number of input query requests entering `Linter::lint`.
    RowsIn,
    /// Number of output query reports leaving `Linter::lint`.
    RowsOut,
}

impl From<SdkRunCount> for CountName {
    fn from(count: SdkRunCount) -> Self {
        match count {
            SdkRunCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            SdkRunCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl<K: Instruments> Drop for LintLeaveGuard<'_, K> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.kit.leave(
                start,
                &[
                    MeasurementCount {
                        name: CountName::from(SdkRunCount::RowsIn),
                        value: self.rows_in,
                    },
                    MeasurementCount {
                        name: CountName::from(SdkRunCount::RowsOut),
                        value: self.rows_out,
                    },
                ],
            );
        }
    }
}

/// Construction and dispatch points measured by the registered SDK linter.
pub(crate) enum LintPoint {
    /// Registration of the full lint graph.
    Registration,
    /// One nonempty lint batch.
    Dispatch,
}

impl From<LintPoint> for PointName {
    fn from(point: LintPoint) -> Self {
        match point {
            LintPoint::Registration => const { instrumentation::point_literal(POINT_LINTER_NEW) },
            LintPoint::Dispatch => const { instrumentation::point_literal(POINT_LINTER_LINT) },
        }
    }
}
