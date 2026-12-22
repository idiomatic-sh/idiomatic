// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive public boundary DTO, newtype, and internal conversion module for the unified `query` use case (nu-hex closes inbound/use_cases/query/ to a single types.rs file and requires every public request, configuration, and report type at the workflow boundary).

//! Public boundary data types, configuration selections, and internal conversions for the
//! unified `query` use case.

use super::constants::{
    COUNT_QUERIES_IN, COUNT_ROWS_OUT, DEFAULT_ROW_LIMIT, EMPTY_HEADINGS_DISPLAY, FLAG_LOWERED,
    FLAG_RAISED, OUTCOME_COMPLETED, OUTCOME_OK, OUTCOME_REFUSED, POINT_QUERY_CALL, POINT_ROWS,
    POINT_ROWS_MEMORY, POINT_ROWS_REPORT, POINT_ROWS_REQUEST, RULE_ID_SEPARATOR,
    UNSPANNED_REFUSAL_DISPLAY,
};
use crate::application::budget::interface::BudgetServicePort;
use crate::application::budget::types::BudgetLimit;
use crate::application::pipeline::constants::{PORT_CACHE, PORT_CORPUS, PORT_MEMORY};
use crate::application::pipeline::interface::BatchServicePort;
use crate::application::pipeline::types::{
    CaseSource, Corpus, CorpusQueryRequest, NamedQuery, PipelineReport, Port, UnclaimedPolicy,
    Unread,
};
use crate::application::spread::types::ShardCap;
use crate::domain::admit::types::{
    FlagState, HostCell, HostNumber, HostRelation, HostRow, HostText, ObservationBinding,
    ParameterCell, ParameterNumber, ParameterNumbers, ParameterTable, ParameterText,
    ParameterValue, ProducerSelection, QueryApplicability, SourceLanguage,
};
use crate::domain::decode::interface::DecodeServicePort;
use crate::domain::decode::types::QueryColumnHeadings;
use crate::domain::decode::types::{
    CellNode, DecodedCell, EmittedColumn, EmittedRow, NodeFile, RowLimit, SkipReason, Skipped,
    Slot, TabularRow, Unknown,
};
use crate::domain::pack_cache::types::PackFrameFault;
use crate::domain::route::types::SourceText;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, CacheLocation,
};
use crate::outbound::cache::types::{
    CachePersistence, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope,
};
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusFile, CorpusListing, FileExecutable, OwnedFileBytes, PathList,
    ProjectAuthorityInputs, RepositorySource,
};
use crate::outbound::load::types::LoadPackFault;
use crate::outbound::load::types::{
    LoadBuildIdentity, PackBuild, PackCacheDirectory, PackCacheLocation, PackCachePolicy,
};
use crate::outbound::memory::types::{
    BudgetBasisPoints, MemoryBudget, MemoryBytes, MemoryFailure, SelectedMemory,
};
use crate::outbound::path_globs::types::Glob;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::session_report::types::RoundTally;
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_engine::answers::types::RowKeeping;

use ryo_engine::cross_file::types::ShardCount;
use ryo_language::author::types::{
    Bytes, FilePath, GivenProjectInventory, ProjectSearchScope, RootPath,
};
use ryo_operators::operands::types::ParameterName;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::cells::types::NodeId;
use ryo_relations::description::types::{
    HostRelationName, HostedColumn, HostedRelation, LanguageName,
};
use ryo_ryoql::check::types::RefusedQuery;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{ByteSpan, ColumnName, Count, RowCount};
use ryo_tree::locate::types::Place;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::vec::IntoIter as VecIntoIter;

/// Caller-supplied engine, language, and loader collaborators passed to [`crate::factory::new`].
pub struct QueryWiring<QueryFiles, QueryPrograms> {
    /// Query Files.
    pub files: QueryFiles,
    /// Query Programs.
    pub programs: QueryPrograms,
}

/// Query Files.
pub struct QueryFiles<QueryWorkersSetup, QuerySources> {
    /// Query Workers Setup.
    pub workers: QueryWorkersSetup,
    /// Query Sources.
    pub sources: QuerySources,
}

/// Query Workers Setup.
pub struct QueryWorkersSetup<Visit, Lend> {
    /// Per-file visit preparation and worker core service.
    pub visit: Visit,
    /// Per-file reader lending service.
    pub lend: Lend,
}

/// Query Sources.
pub struct QuerySources<Openers, Population> {
    /// Whole-file opener selection service.
    pub openers: Openers,
    /// Cross-file project population service.
    pub population: Population,
}

/// Query Programs.
pub struct QueryPrograms<QueryLanguages, QueryPacks> {
    /// Query Languages.
    pub languages: QueryLanguages,
    /// Query Packs.
    pub packs: QueryPacks,
}

/// Query Languages.
pub struct QueryLanguages<Dictionaries, Language> {
    /// Shared dictionary interning service.
    pub dictionaries: Dictionaries,
    /// Linked languages port.
    pub language: Language,
}

/// Query Packs.
pub struct QueryPacks<Load, Snapshots> {
    /// Lowering and program loading service.
    pub load: Load,
    /// Program snapshot codec used by `.ryopack` caching.
    pub snapshots: Snapshots,
}

impl<A, B> Debug for QueryWiring<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryWiring))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryFiles<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryFiles))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryWorkersSetup<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryWorkersSetup))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QuerySources<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QuerySources))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryPrograms<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryPrograms))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryLanguages<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryLanguages))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryPacks<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryPacks))
            .finish_non_exhaustive()
    }
}

/// Caller-supplied cross-file shard evaluator inputs wired to the workflow's single memory budget.
pub struct QueryEvaluateWiring<QueryEvaluation, QueryLocations> {
    /// Query Evaluation.
    pub engine: QueryEvaluation,
    /// Query Locations.
    pub source: QueryLocations,
}

/// Query Evaluation.
pub struct QueryEvaluation<Services, Completeness> {
    /// Worker stores, answers, framing, readiness, and repeat policies.
    pub services: Services,
    /// Operator runner, catalog, and completeness classifier bundle.
    pub completeness: Completeness,
}

/// Query Locations.
pub struct QueryLocations<Locate, Trees> {
    /// Line/column locator cloned per shard worker.
    pub locate: Locate,
    /// Syntax tree catalog for shard evaluation.
    pub trees: Trees,
}

impl<A, B> Debug for QueryEvaluateWiring<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryEvaluateWiring))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryEvaluation<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryEvaluation))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryLocations<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryLocations))
            .finish_non_exhaustive()
    }
}

/// Caller-supplied cross-file worker collaborators bound inside [`crate::factory::new`].
pub struct QueryCrossFileWiring<QueryTransfer, QueryProjects> {
    /// Query Transfer.
    pub transfer: QueryTransfer,
    /// Query Projects.
    pub projects: QueryProjects,
}

/// Query Transfer.
pub struct QueryTransfer<Stores, Carry> {
    /// Shared table store factory.
    pub stores: Stores,
    /// Handover join and transfer service.
    pub carry: Carry,
}

/// Query Projects.
pub struct QueryProjects<ProjectCollect, QueryReaders> {
    /// Closed project input collector.
    pub project_collect: ProjectCollect,
    /// Query Readers.
    pub readers: QueryReaders,
}

/// Query Readers.
pub struct QueryReaders<Framing, LastReader> {
    /// Cross-file request framing service.
    pub framing: Framing,
    /// Last-reader release service.
    pub last_reader: LastReader,
}

impl<A, B> Debug for QueryCrossFileWiring<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryCrossFileWiring))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryTransfer<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryTransfer))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryProjects<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryProjects))
            .finish_non_exhaustive()
    }
}
impl<A, B> Debug for QueryReaders<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryReaders))
            .finish_non_exhaustive()
    }
}

/// Pure-data adapter and execution policy configuration passed to [`crate::factory::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryConfig {
    /// Findings cache adapter selection.
    pub cache: CacheSelection,
    /// Repository corpus adapter selection.
    pub corpus: CorpusSelection,
    /// On-disk `.ryopack` precompiled rule-pack cache policy.
    pub pack_cache: PackCacheSelection,
    /// Host memory budget and probe selection.
    pub memory: MemorySelection,
    /// Worker scheduler selection.
    pub scheduler: SchedulerSelection,
    /// Worker concurrency cap applied specifically to closed-project cross-file shard fan-out
    /// independently of per-file scan workers.
    pub closed_workers: ClosedWorkersLimit,
    /// Cumulative session report selection.
    pub session_report: SessionReportSelection,
    /// Per-rule duplicate-key retention policy for `query()` / `query_batch()`.
    pub row_keeping: RowKeeping,
    /// Whether unclaimed non-code files are surfaced in `QueryReport::unread` for `query()` / `query_batch()`.
    pub unclaimed: UnclaimedFiles,
}

impl Default for QueryConfig {
    fn default() -> Self {
        Self {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: Vec::new(),
                inventory: GivenProjectInventory::default(),
            },
            pack_cache: PackCacheSelection::Disabled,
            memory: MemorySelection::SysinfoUnbounded,
            scheduler: SchedulerSelection::Sequential,
            closed_workers: ClosedWorkersLimit::SchedulerWidth,
            session_report: SessionReportSelection::Off,
            row_keeping: RowKeeping::OnePerKey,
            unclaimed: UnclaimedFiles::Ignore,
        }
    }
}

/// Explicit binary build identity tag scoping findings or rule-pack caches.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryBuildTag(pub String);

/// Closed-project cross-file worker concurrency cap applied independently of per-file scan workers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClosedWorkersLimit {
    /// Share the configured scheduler's full worker width for cross-file shards.
    #[default]
    SchedulerWidth,
    /// Cap closed-project cross-file shard fan-out to at most this many workers.
    Capped(QueryWorkers),
}

/// Binary build identity status reported for the configured findings cache store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryBuildIdentity {
    /// Cache store is scoped to a concrete binary build tag (for example, an on-disk file cache).
    Tagged(QueryBuildTag),
    /// Cache store does not use a binary build identity (in-memory or discard cache).
    Unscoped,
}

impl From<String> for QueryBuildTag {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for QueryBuildTag {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<QueryBuildTag> for String {
    fn from(value: QueryBuildTag) -> Self {
        value.0
    }
}

impl AsRef<str> for QueryBuildTag {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for QueryBuildTag {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Diagnostic or refusal text carried across the public query boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryDiagnostic(pub String);

impl From<String> for QueryDiagnostic {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for QueryDiagnostic {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<QueryDiagnostic> for String {
    fn from(value: QueryDiagnostic) -> Self {
        value.0
    }
}

impl AsRef<str> for QueryDiagnostic {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for QueryDiagnostic {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Formatted cumulative session report line emitted by [`SessionReportSelection::CheckSessionLine`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySessionLine(pub String);

impl From<String> for QuerySessionLine {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<QuerySessionLine> for String {
    fn from(value: QuerySessionLine) -> Self {
        value.0
    }
}

impl AsRef<str> for QuerySessionLine {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for QuerySessionLine {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Memory byte quantity supplied at the public query boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryMemoryBytes(pub u64);

impl From<u64> for QueryMemoryBytes {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<QueryMemoryBytes> for u64 {
    fn from(value: QueryMemoryBytes) -> Self {
        value.0
    }
}

impl Display for QueryMemoryBytes {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Fraction of total host memory in basis points (`0..=10_000`) for memory budgeting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryBasisPoints(pub u16);

impl From<u16> for QueryBasisPoints {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<QueryBasisPoints> for u16 {
    fn from(value: QueryBasisPoints) -> Self {
        value.0
    }
}

/// Requested worker thread count for [`SchedulerSelection::Rayon`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryWorkers(pub u32);

impl From<u32> for QueryWorkers {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<QueryWorkers> for u32 {
    fn from(value: QueryWorkers) -> Self {
        value.0
    }
}

/// Signed 64-bit integer value carried in query cells, parameters, and host tables.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryNumber(pub i64);

impl Debug for QueryNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Debug::fmt(&self.0, f)
    }
}

impl Display for QueryNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

impl From<i64> for QueryNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<QueryNumber> for i64 {
    fn from(value: QueryNumber) -> Self {
        value.0
    }
}

/// UTF-8 scalar text value carried in query cells, parameters, and host tables.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryValueText(pub String);

impl Debug for QueryValueText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Debug::fmt(&self.0, f)
    }
}

impl Display for QueryValueText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

impl From<String> for QueryValueText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for QueryValueText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<QueryValueText> for String {
    fn from(value: QueryValueText) -> Self {
        value.0
    }
}

impl AsRef<str> for QueryValueText {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

/// Owned UTF-8 source text for an in-memory file in [`InlineSource`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySourceBody(pub String);

impl From<String> for QuerySourceBody {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for QuerySourceBody {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<QuerySourceBody> for String {
    fn from(value: QuerySourceBody) -> Self {
        value.0
    }
}

impl AsRef<str> for QuerySourceBody {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

/// Glob pattern text selecting or excluding repository file paths.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryGlob(pub String);

impl From<String> for QueryGlob {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for QueryGlob {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<QueryGlob> for String {
    fn from(value: QueryGlob) -> Self {
        value.0
    }
}

impl AsRef<str> for QueryGlob {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

/// Findings cache adapter choice selected at construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheSelection {
    /// Discard every cache write and always read empty.
    Discard,
    /// Retain warm cache scopes in memory for the lifetime of this use case.
    Memory,
    /// Persist warm cache scopes in an on-disk `findings.bin` store keyed by the running binary.
    FileRunning {
        /// Directory hosting `findings.bin`.
        directory: PathBuf,
    },
    /// Persist warm cache scopes in an on-disk `findings.bin` store keyed by an explicit build ID.
    FileExplicit {
        /// Directory hosting `findings.bin`.
        directory: PathBuf,
        /// Explicit binary build identity string.
        build: QueryBuildTag,
    },
    /// Configure an on-disk store that reports a pre-recorded build identification failure.
    FileUnavailable {
        /// Directory hosting `findings.bin`.
        directory: PathBuf,
        /// Diagnostic failure wording.
        failure: QueryDiagnostic,
    },
}

/// On-disk `.ryopack` precompiled rule-pack cache selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PackCacheSelection {
    /// Disable on-disk pack caching and always lower fresh.
    #[default]
    Disabled,
    /// Persist and restore refusal-free compiled packs scoped by the running binary build ID.
    Running {
        /// Cache root directory hosting the `packs/` subdirectory.
        directory: PathBuf,
    },
    /// Persist and restore refusal-free compiled packs scoped by an explicit build ID.
    Explicit {
        /// Cache root directory hosting the `packs/` subdirectory.
        directory: PathBuf,
        /// Explicit binary build identity string.
        build: QueryBuildTag,
    },
    /// Disable on-disk pack caching when a cache directory exists but build identity is unavailable.
    Unavailable {
        /// Cache root directory hosting the `packs/` subdirectory.
        directory: PathBuf,
    },
}

/// Repository corpus adapter choice selected at construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorpusSelection {
    /// Serve files exclusively from an in-memory file table and project inventory.
    Memory {
        /// In-memory repository files.
        files: Vec<MemoryFile>,
        /// Project entry inventory for closed-project lookups.
        inventory: GivenProjectInventory,
    },
    /// Walk and read files beneath `root` honoring ignore rules and skipped directories.
    Disk {
        /// Repository root directory.
        root: RootPath,
        /// In-memory files overlaid beside the walked root.
        beside: Vec<MemoryFile>,
        /// Directory names skipped during corpus walks.
        skipped_directories: Vec<FilePath>,
    },
    /// Walk and read files dynamically beneath each request's `root`, sharing one workflow
    /// instance, scheduler pool, cache, session reporter, and memory budget across all roots.
    DynamicDisk {
        /// In-memory files overlaid beside each request's walked root.
        beside: Vec<MemoryFile>,
        /// Directory names skipped during corpus walks.
        skipped_directories: Vec<FilePath>,
    },
}

/// Host memory probe choice selected at construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemorySelection {
    /// Probe live host memory via `sysinfo` with no memory ceiling (`u64::MAX`).
    SysinfoUnbounded,
    /// Probe live host memory via `sysinfo` capped at currently available machine memory.
    SysinfoMachine,
    /// Probe live host memory via `sysinfo` capped at an explicit byte ceiling.
    SysinfoBytes(QueryMemoryBytes),
    /// Probe live host memory via `sysinfo` capped at a fraction of total RAM in basis points (`0..=10_000`).
    SysinfoFractionBps(QueryBasisPoints),
    /// Use deterministic fixed budget and resident-byte readings (or failure diagnostics).
    Fixed {
        /// Fixed budget reading in bytes or unreadable failure wording.
        budget: Result<QueryMemoryBytes, QueryDiagnostic>,
        /// Fixed resident-bytes reading or unreadable failure wording.
        resident: Result<QueryMemoryBytes, QueryDiagnostic>,
    },
}

/// Worker scheduler choice selected at construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchedulerSelection {
    /// Execute every shard sequentially on the calling thread.
    Sequential,
    /// Dispatch shards across a Rayon worker pool with the requested worker thread count.
    Rayon(QueryWorkers),
    /// Fail every runnable dispatch with an unavailable-scheduler diagnostic.
    Unavailable(QueryDiagnostic),
}

/// Cumulative session reporting sink selected at construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionReportSelection {
    /// Silent no-op reporter returning [`SessionReportOutput::Absent`].
    Off,
    /// Accumulate a formatted check-session summary line.
    CheckSessionLine,
    /// Emit structured tracing node-counter events.
    NodeCountersEvent,
}

/// Cumulative session report returned by [`super::interface::QueryUseCase::session_report`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionReportOutput {
    /// Reporter is silent or no line was produced.
    Absent,
    /// Formatted cumulative session report line.
    Line(QuerySessionLine),
}

/// Marker selecting the built-in unspanned refusal adapter without specifying a callback type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnspannedRefusal;

impl Display for UnspannedRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(UNSPANNED_REFUSAL_DISPLAY)
    }
}

/// Refusal attribution policy selected at construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalSelection<Rf = fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution> {
    /// Use the built-in unspanned refusal adapter.
    Unspanned,
    /// Delegate refused rules to the supplied attribution callback.
    Custom(Rf),
}

impl From<UnspannedRefusal> for RefusalSelection {
    fn from(_value: UnspannedRefusal) -> Self {
        Self::Unspanned
    }
}

/// Marker selecting the built-in empty query-headings adapter without specifying a callback type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyHeadings;

impl Display for EmptyHeadings {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(EMPTY_HEADINGS_DISPLAY)
    }
}

/// Query heading resolution policy selected at construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryHeadingsSelection<Hd = fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>> {
    /// Use the built-in empty query-headings adapter.
    Empty,
    /// Delegate heading resolution to the supplied callback.
    Custom(Hd),
}

impl From<EmptyHeadings> for QueryHeadingsSelection {
    fn from(_value: EmptyHeadings) -> Self {
        Self::Empty
    }
}

/// Static dispatch between the default headings adapter and a caller-supplied closure.
#[derive(Debug)]
pub(crate) enum SelectedHeadings<E, F> {
    /// Default empty headings port adapter.
    Port(E),
    /// Caller-supplied heading resolution closure.
    Custom(F),
}

/// Attribution result returned by a custom refusal callback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalAttribution {
    /// Spanned refusal attributed to source text.
    Spanned(RefusedQuery),
    /// No source span could be attributed.
    Unspanned,
}

/// Boolean flag state exposed in parameter and decoded cell vocabularies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryFlag {
    /// Raised (true).
    Raised,
    /// Lowered (false).
    Lowered,
}

impl Display for QueryFlag {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Raised => f.write_str(FLAG_RAISED),
            Self::Lowered => f.write_str(FLAG_LOWERED),
        }
    }
}

/// Whether a decoded syntax node's originating file path was resolved from the answer vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryNodeFile {
    /// Resolved repository-relative file path.
    Known(FilePath),
    /// File path was absent from the answer word table.
    Unknown,
}

/// Decoded syntax node identity with its resolved file path state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryNode {
    /// Raw packed syntax node identity (`file_id << 32 | node_position`).
    pub id: NodeId,
    /// Resolved repository-relative file path when known.
    pub file: QueryNodeFile,
}

/// One decoded non-null cell value inside an emitted row or tabular cell.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryCell {
    /// Repository-relative file path.
    File(FilePath),
    /// Syntax node identity.
    Node(QueryNode),
    /// Byte span in a source file.
    Span(ByteSpan),
    /// Decoded UTF-8 symbol or text value.
    Symbol(QueryValueText),
    /// Signed 64-bit integer.
    Number(QueryNumber),
    /// Boolean flag state.
    Flag(QueryFlag),
}

impl Display for QueryCell {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::File(path) => f.write_str(path.as_ref()),
            Self::Node(node) => write!(f, "{}", u64::from(node.id)),
            Self::Span(span) => write!(f, "{}..{}", u32::from(span.start), u32::from(span.end)),
            Self::Symbol(text) => f.write_str(text.as_ref()),
            Self::Number(number) => write!(f, "{number}"),
            Self::Flag(flag) => write!(f, "{flag}"),
        }
    }
}

/// Decoded value slot: either a present [`QueryCell`] or absent (`Nothing`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuerySlot {
    /// Present typed cell value.
    Value(QueryCell),
    /// Absent (null or unprojected) slot.
    #[default]
    Nothing,
}

/// One named column cell emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryColumn {
    /// Projected column name.
    pub name: ColumnName,
    /// Decoded cell value or `QuerySlot::Nothing`.
    pub value: QuerySlot,
}

/// One decoded row emitted by a query rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryRow {
    /// Identifier of the rule that emitted this row.
    pub rule_id: RuleId,
    /// Decoded subject value.
    pub subject: QuerySlot,
    /// Deduplication key among the rule's emitted rows.
    pub dedup_key: Vec<QuerySlot>,
    /// Source coordinate (`Place::At` or `Place::Missing`).
    pub location: Place,
    /// Named projected columns in emit schema order.
    pub values: Vec<QueryColumn>,
}

/// Why a rule was skipped on a file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuerySkipReason {
    /// Syntax recovery rejected the file under `AcceptedSyntax` applicability.
    SyntaxError,
    /// No linked language claimed the file.
    UnclaimedLanguage,
    /// Glob include/exclude selection omitted the file.
    ExcludedByGlob,
    /// Another diagnostic skip reason.
    Other(QueryDiagnostic),
}

/// One rule skipped on a specific repository file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuerySkipped {
    /// Identifier of the skipped rule.
    pub rule_id: RuleId,
    /// Repository-relative file path.
    pub file: FilePath,
    /// Reason the rule was skipped.
    pub cause: QuerySkipReason,
}

/// One partial-evidence unknown reported by a rule on a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryUnknown {
    /// Identifier of the rule reporting partial evidence.
    pub rule_id: RuleId,
    /// Repository-relative file path.
    pub file: FilePath,
    /// Explanation of the missing evidence.
    pub detail: QueryDiagnostic,
}

/// Maximum number of rows retained in a [`RunReport`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaxRows(pub usize);

impl Default for MaxRows {
    fn default() -> Self {
        Self(DEFAULT_ROW_LIMIT)
    }
}

impl From<usize> for MaxRows {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<MaxRows> for usize {
    fn from(value: MaxRows) -> Self {
        value.0
    }
}

/// One projected tabular row in a [`RunReport`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryTableRow {
    /// Ordered cell slots matching the report's columns.
    pub cells: Vec<QuerySlot>,
}

/// Display helper formatting a slice of [`RuleId`] values separated by `, `.
#[derive(Debug)]
pub(crate) struct RuleIdList<'a>(pub(crate) &'a [RuleId]);

impl Display for RuleIdList<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        for (idx, id) in self.0.iter().enumerate() {
            if idx > 0_usize {
                f.write_str(RULE_ID_SEPARATOR)?;
            }
            write!(f, "{id}")?;
        }
        Ok(())
    }
}

/// Input request for [`super::interface::QueryUseCase::rows`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    /// Repository root directory on disk.
    pub root: PathBuf,
    /// One or more RyoQL queries to evaluate in input order.
    pub queries: Vec<RyoQlQuery>,
    /// Maximum number of rows retained in [`RunReport::rows`].
    pub limit: MaxRows,
}

/// Finished tabular result returned by [`super::interface::QueryUseCase::rows`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunReport {
    /// Unioned column headings across all queries.
    pub columns: Vec<ColumnName>,
    /// Projected rows truncated to `request.limit`.
    pub rows: Vec<QueryTableRow>,
    /// Total rows emitted before truncation.
    pub total: RowCount,
    /// Count of rows retained in `rows`.
    pub shown: RowCount,
    /// Files that could not be read or claimed during the run.
    pub unread: Vec<UnreadFile>,
    /// Typed per-round execution and refusal counters captured for this run.
    pub round_tally: QueryRoundTally,
}

/// Which outbound port failed in [`super::errors::QueryError::Io`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FailedPort {
    /// Repository file corpus port.
    Corpus,
    /// Host memory budget and usage port.
    Memory,
    /// Findings cache persistence port.
    Cache,
}

impl Display for FailedPort {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Corpus => f.write_str(PORT_CORPUS),
            Self::Memory => f.write_str(PORT_MEMORY),
            Self::Cache => f.write_str(PORT_CACHE),
        }
    }
}

/// Policy controlling whether unclaimed non-code files are surfaced in [`QueryReport::unread`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnclaimedFiles {
    /// Ignore files not claimed by any linked language (`query` mode).
    #[default]
    Ignore,
    /// Report unclaimed non-code files in `unread` (`rows` mode).
    Report,
}

/// Effective executable permission state for a repository file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExecutableMode {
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

/// One in-memory repository file supplied in [`CorpusSelection::Memory`] or `beside`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryFile {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Owned file bytes.
    pub data: Bytes,
    /// Executable permission metadata.
    pub permission: ExecutableMode,
}

/// One file path that could not be read or claimed during a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadFile {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: QueryDiagnostic,
}

/// One in-memory UTF-8 file carried in [`QueryCorpus::Given`] or [`BatchQueryRequest::overlay`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSource {
    /// Repository-relative file path.
    pub path: FilePath,
    /// UTF-8 source content.
    pub source: QuerySourceBody,
    /// Executable permission metadata.
    pub permission: ExecutableMode,
}

/// How an on-disk corpus lists candidate paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskListing {
    /// Walk the repository root.
    Walked,
    /// Restrict the corpus to an explicit list of paths.
    Listed(Vec<FilePath>),
}

/// Where a [`BatchQueryRequest`] draws its candidate files from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryCorpus {
    /// Only the given in-memory sources (no physical disk access).
    Given(Vec<InlineSource>),
    /// Files supplied by the configured corpus adapter.
    Disk(DiskListing),
}

/// Source of repository authority for closed project readers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProjectRepository {
    /// Use the active corpus adapter.
    #[default]
    FromCorpus,
    /// Consult only supplied project evidence.
    Given,
    /// Resolve physical reads against this native base directory.
    Disk(PathBuf),
}

/// Source of closed-project path inventory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProjectInventory {
    /// Use the active corpus inventory.
    #[default]
    FromCorpus,
    /// Preserve this exact immutable listing, including an explicitly empty list.
    Listed(Vec<FilePath>),
}

/// Authority and inventory selectors for closed project readers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryProjectAuthority {
    /// Repository root authority selector.
    pub repository: ProjectRepository,
    /// Closed path inventory selector.
    pub inventory: ProjectInventory,
}

/// Project-level authority, inventory, and search scope bundled on a [`BatchQueryRequest`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryProjectScope {
    /// Independent authority and inventory for closed readers.
    pub authority: QueryProjectAuthority,
    /// Supplied path kinds and completeness for given inventories.
    pub given_inventory: GivenProjectInventory,
    /// Project search scope for cross-file resolution.
    pub search_scope: ProjectSearchScope,
}

/// Source-language selection policy for a [`BatchQueryRequest`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum QueryLanguage {
    /// Recognize each file's language from linked language providers.
    #[default]
    Recognized,
    /// Force every file through the named linked language.
    Named(LanguageName),
}

/// Syntax-error applicability policy for a rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RuleApplicability {
    /// Run even when the parser recovered from syntax errors.
    #[default]
    Always,
    /// Skip files with syntax errors.
    AcceptedSyntax,
}

/// One cell in a structured parameter table row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleParameterCell {
    /// Text cell.
    Text(QueryValueText),
    /// Signed integer cell.
    Number(QueryNumber),
    /// Boolean flag cell.
    Flag(QueryFlag),
}

/// Value bound to a named RyoQL rule parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleParameter {
    /// Boolean flag scalar.
    Flag(QueryFlag),
    /// Integer scalar.
    Number(QueryNumber),
    /// Text scalar.
    Text(QueryValueText),
    /// Integer list.
    Numbers(Vec<QueryNumber>),
    /// Text set/list.
    Texts(Vec<QueryValueText>),
    /// Ordered sequence of text sets.
    TextSets(Vec<Vec<QueryValueText>>),
    /// Ordered sequence of structured parameter tables.
    Tables(Vec<BTreeMap<ColumnName, RuleParameterCell>>),
}

/// Which producing rules feed a [`RuleObservation`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RuleProducers {
    /// All compatible rules present in the request other than the consumer itself.
    #[default]
    All,
    /// Explicit ordered list of producing rule identifiers.
    Named(Vec<RuleId>),
}

/// One observation binding declared on a [`QueryRule`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleObservation {
    /// Written observation name consumed by the rule.
    pub alias: ObservationName,
    /// Producer output name read from each producing rule.
    pub producer_output: ObservationName,
    /// Expected column names in order.
    pub columns: Vec<ColumnName>,
    /// Producers feeding this observation.
    pub producers: RuleProducers,
}

/// Include and exclude glob filters attached to a [`QueryRule`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RulePathFilter {
    /// File path globs that must match.
    pub include: Vec<QueryGlob>,
    /// File path globs that exclude files.
    pub exclude: Vec<QueryGlob>,
}

/// One named rule inside a [`BatchQueryRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryRule {
    /// Observation bindings active for this rule.
    pub observations: Vec<RuleObservation>,
    /// Parsed RyoQL query text.
    pub query: RyoQlQuery,
    /// Syntax-recovery applicability policy.
    pub applicability: RuleApplicability,
    /// Bound rule parameters keyed by parameter name.
    pub parameters: BTreeMap<ParameterName, RuleParameter>,
    /// Include and exclude path globs narrowing this rule.
    pub path_filter: RulePathFilter,
}

/// One cell value in a caller-supplied host relation row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryHostCell {
    /// Repository file path.
    File(FilePath),
    /// Text cell.
    Text(QueryValueText),
    /// Integer cell.
    Number(QueryNumber),
}

/// One row of a caller-supplied host relation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryHostRow {
    /// Cells in declared column order.
    pub cells: Vec<QueryHostCell>,
}

/// Caller-supplied host relation table bound to a [`BatchQueryRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryHostTable {
    /// Relation name referenced in RyoQL `from` clauses.
    pub relation: HostRelationName,
    /// Column schema in row order.
    pub schema: Vec<HostedColumn>,
    /// Relation rows.
    pub records: Vec<QueryHostRow>,
}

/// One query execution request over a repository corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchQueryRequest {
    /// Root folder that request paths are relative to.
    pub root: PathBuf,
    /// Source of repository files (`Given` or `Disk`).
    pub corpus: QueryCorpus,
    /// Additional in-memory overlay files applied beside `corpus`.
    pub overlay: Vec<InlineSource>,
    /// Named query rules keyed by [`RuleId`].
    pub rules: BTreeMap<RuleId, QueryRule>,
    /// Request-level path globs selecting candidate files.
    pub file_globs: Vec<QueryGlob>,
    /// Caller-supplied host relations and rows.
    pub host_tables: Vec<QueryHostTable>,
    /// Active source language policy (`Recognized` or `Named`).
    pub language: QueryLanguage,
    /// Closed-project authority, inventory, and search scope.
    pub project: QueryProjectScope,
}

/// 16-byte scope key identifying one persisted findings entry at the public boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryScopeKey(pub [u8; 16]);

impl From<[u8; 16]> for QueryScopeKey {
    fn from(value: [u8; 16]) -> Self {
        Self(value)
    }
}

impl From<QueryScopeKey> for [u8; 16] {
    fn from(value: QueryScopeKey) -> Self {
        value.0
    }
}

/// One persisted findings scope entry exchanged through `QueryUseCase::{cache_read, cache_keep}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryKeptScope {
    /// Deterministic 16-byte scope key.
    pub key: QueryScopeKey,
    /// Opaque encoded findings payload bytes.
    pub payload: Bytes,
}

/// Ordered batch of [`BatchQueryRequest`] items passed to
/// [`super::interface::QueryUseCase::query_batch`] and
/// [`super::interface::QueryUseCase::query_batch_with_tally`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchQueryRequests(pub Vec<BatchQueryRequest>);

impl Deref for BatchQueryRequests {
    type Target = Vec<BatchQueryRequest>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for BatchQueryRequests {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<BatchQueryRequest>> for BatchQueryRequests {
    fn from(value: Vec<BatchQueryRequest>) -> Self {
        Self(value)
    }
}

impl From<BatchQueryRequests> for Vec<BatchQueryRequest> {
    fn from(value: BatchQueryRequests) -> Self {
        value.0
    }
}

impl FromIterator<BatchQueryRequest> for BatchQueryRequests {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = BatchQueryRequest>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for BatchQueryRequests {
    type Item = BatchQueryRequest;
    type IntoIter = VecIntoIter<BatchQueryRequest>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a BatchQueryRequests {
    type Item = &'a BatchQueryRequest;
    type IntoIter = SliceIter<'a, BatchQueryRequest>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Ordered per-slot outcomes returned by [`super::interface::QueryUseCase::query_batch`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchQueryOutcomes<E>(pub Vec<Result<QueryReport, E>>);

/// Persisted findings scopes passed to [`super::interface::QueryUseCase::cache_keep`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryKeptScopes(pub Vec<QueryKeptScope>);

impl Deref for QueryKeptScopes {
    type Target = Vec<QueryKeptScope>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for QueryKeptScopes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<QueryKeptScope>> for QueryKeptScopes {
    fn from(value: Vec<QueryKeptScope>) -> Self {
        Self(value)
    }
}

impl From<QueryKeptScopes> for Vec<QueryKeptScope> {
    fn from(value: QueryKeptScopes) -> Self {
        value.0
    }
}

impl FromIterator<QueryKeptScope> for QueryKeptScopes {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = QueryKeptScope>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for QueryKeptScopes {
    type Item = QueryKeptScope;
    type IntoIter = VecIntoIter<QueryKeptScope>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a QueryKeptScopes {
    type Item = &'a QueryKeptScope;
    type IntoIter = SliceIter<'a, QueryKeptScope>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Whether the bound findings cache retains entries or discards every write.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryCachePersistence {
    /// Cache retains written scopes (in memory or on disk).
    Active,
    /// Cache discards every write and always reads empty.
    Discard,
}

/// Snapshot returned by [`super::interface::QueryUseCase::cache_read`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryCacheSnapshot {
    /// Retained scopes in deterministic oldest-to-newest order.
    pub scopes: Vec<QueryKeptScope>,
    /// Effective persistence mode of the bound cache adapter.
    pub persistence: QueryCachePersistence,
}

/// Outcome returned by [`super::interface::QueryUseCase::cache_keep`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryCacheKeepOutcome {
    /// Scopes were merged into the active cache store.
    Kept,
    /// Cache is configured to discard writes; scopes were ignored cleanly.
    Discarded,
}

/// Typed per-round execution, scan, and refusal counters captured for one workflow round without
/// mixing concurrent rounds or requiring string parsing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryRoundTally {
    /// Total result slots returned in this round.
    pub calls: QueryNumber,
    /// Input rules before admission, including refused rules.
    pub requests: QueryNumber,
    /// Failed result slots in this round.
    pub failed_calls: QueryNumber,
    /// Distinct schedule programs compiled or restored.
    pub programs: QueryNumber,
    /// Distinct schedule bindings across admitted programs.
    pub bindings: QueryNumber,
    /// Distinct candidate source files across admitted slots.
    pub sources: QueryNumber,
    /// Deferred on-disk file reads performed during parallel scan.
    pub reads: QueryNumber,
    /// Files parsed during parallel scan.
    pub parses: QueryNumber,
    /// Evaluations skipped (glob, language, or syntax recovery).
    pub skipped: QueryNumber,
    /// Rule evaluations executed.
    pub evaluated: QueryNumber,
    /// Rule evaluations that emitted at least one row.
    pub productive: QueryNumber,
    /// Per-file executor refusals.
    pub refused_files: QueryNumber,
    /// Failed result slots count.
    pub refused: QueryNumber,
    /// Literal screen positions examined.
    pub literal_positions: QueryNumber,
    /// Distinct rule/file pairs examined.
    pub distinct_pairs: QueryNumber,
    /// Certified pairs proven during screen preparation.
    pub certified: QueryNumber,
    /// Certified exact witness roots proven during screen preparation.
    pub bound_proofs: QueryNumber,
    /// Evaluations that produced zero rows.
    pub empty: QueryNumber,
    /// Requirement programs opened.
    pub requirement_programs: QueryNumber,
    /// Requirement bindings opened.
    pub requirement_bindings: QueryNumber,
    /// Distinct visit projects constructed.
    pub visit_projects: QueryNumber,
    /// Reused binding entries.
    pub reused_binding_entries: QueryNumber,
    /// Bulk screen files evaluated.
    pub bulk_screen_files: QueryNumber,
    /// Total evaluation step runs executed.
    pub step_runs: QueryNumber,
    /// Total syntax/table nodes constructed.
    pub nodes_made: QueryNumber,
    /// Failed result counts grouped by original refusal/failure diagnostic.
    pub reasons: BTreeMap<QueryDiagnostic, QueryNumber>,
}

/// Completed findings report returned for one slot of [`super::interface::QueryUseCase::query`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryReport {
    /// Emitted rows across all rules in deterministic order.
    pub rows: Vec<QueryRow>,
    /// Files that could not be read or claimed.
    pub unread: Vec<UnreadFile>,
    /// Partial-evidence unknowns reported by rules.
    pub unknowns: Vec<QueryUnknown>,
    /// Rules skipped on specific files.
    pub skipped: Vec<QuerySkipped>,
    /// Typed per-round execution and refusal counters captured for this round.
    pub round_tally: QueryRoundTally,
}

/// Completed batch output paired with the typed per-round [`QueryRoundTally`] returned by
/// [`super::interface::QueryUseCase::query_batch_with_tally`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryBatchReport<E> {
    /// Per-slot query outcomes in original request order.
    pub results: Vec<Result<QueryReport, E>>,
    /// Typed per-round counters and refusal reasons captured across the entire batch.
    pub round_tally: QueryRoundTally,
}

/// Internal validated rows request prepared before memory checks and pipeline execution.
pub(super) struct PlannedRowsRequest {
    /// Resolved headings per query in input order.
    pub(super) heading_names: Vec<QueryColumnHeadings>,
    /// Zero-padded sequential rule identifiers in input order.
    pub(super) rule_ids: Vec<RuleId>,
    /// Prepared internal pipeline request.
    pub(super) query_request: CorpusQueryRequest,
}

/// Measuring points recorded at the unified `query` use-case boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryUseCasePoint {
    /// Entry/exit around `QueryUseCase::query`.
    Call,
    /// Whole `QueryUseCase::rows` call.
    Rows,
    /// Memory budget probes before and after `rows` execution.
    RowsMemory,
    /// Heading resolution and request construction for `rows`.
    RowsRequest,
    /// Tabular report projection for `rows`.
    RowsReport,
}

impl From<QueryUseCasePoint> for PointName {
    fn from(value: QueryUseCasePoint) -> Self {
        match value {
            QueryUseCasePoint::Call => const { instrumentation::point_literal(POINT_QUERY_CALL) },
            QueryUseCasePoint::Rows => const { instrumentation::point_literal(POINT_ROWS) },
            QueryUseCasePoint::RowsMemory => {
                const { instrumentation::point_literal(POINT_ROWS_MEMORY) }
            }
            QueryUseCasePoint::RowsRequest => {
                const { instrumentation::point_literal(POINT_ROWS_REQUEST) }
            }
            QueryUseCasePoint::RowsReport => {
                const { instrumentation::point_literal(POINT_ROWS_REPORT) }
            }
        }
    }
}

/// Outcomes recorded at [`QueryUseCasePoint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryUseCaseOutcome {
    /// Batch completed cleanly.
    Completed,
    /// Rows request completed cleanly.
    Ok,
    /// Rows request refused or failed.
    Refused,
}

impl From<QueryUseCaseOutcome> for OutcomeName {
    fn from(value: QueryUseCaseOutcome) -> Self {
        match value {
            QueryUseCaseOutcome::Completed => {
                const { instrumentation::outcome_literal(OUTCOME_COMPLETED) }
            }
            QueryUseCaseOutcome::Ok => const { instrumentation::outcome_literal(OUTCOME_OK) },
            QueryUseCaseOutcome::Refused => {
                const { instrumentation::outcome_literal(OUTCOME_REFUSED) }
            }
        }
    }
}

/// Counts recorded on `QueryUseCase::rows`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RowsCount {
    /// Input query count.
    QueriesIn,
    /// Total rows counted before truncation.
    RowsOut,
}

impl From<RowsCount> for CountName {
    fn from(value: RowsCount) -> Self {
        match value {
            RowsCount::QueriesIn => const { instrumentation::count_literal(COUNT_QUERIES_IN) },
            RowsCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

// ---------------------------------------------------------------------------
// Boundary conversions between inbound DTOs and internal layer types
// ---------------------------------------------------------------------------

/// Crate-internal projection wrapper keeping internal `From` impls off public boundary types.
#[derive(Debug)]
pub(crate) struct Boundary<T>(pub(crate) T);

impl From<Port> for Boundary<FailedPort> {
    fn from(value: Port) -> Self {
        Self(match value {
            Port::Corpus => FailedPort::Corpus,
            Port::Memory => FailedPort::Memory,
        })
    }
}

impl From<Count> for QueryNumber {
    fn from(value: Count) -> Self {
        Self(i64::try_from(usize::from(value)).unwrap_or(i64::MAX))
    }
}

impl From<RoundTally> for Boundary<QueryRoundTally> {
    fn from(tally: RoundTally) -> Self {
        let mut reasons = BTreeMap::new();
        for (reason, count) in tally.reasons {
            let _prev = reasons.insert(
                QueryDiagnostic::from(reason.as_ref()),
                QueryNumber::from(count),
            );
        }
        let failed = QueryNumber::from(tally.refused);
        Self(QueryRoundTally {
            calls: QueryNumber::from(tally.calls),
            requests: QueryNumber::from(tally.requests),
            failed_calls: failed,
            programs: QueryNumber::from(tally.programs),
            bindings: QueryNumber::from(tally.bindings),
            sources: QueryNumber::from(tally.sources),
            reads: QueryNumber::from(tally.reads),
            parses: QueryNumber::from(tally.files),
            skipped: QueryNumber::from(tally.skipped),
            evaluated: QueryNumber::from(tally.evaluated),
            productive: QueryNumber::from(tally.productive),
            refused_files: QueryNumber::from(tally.refused_files),
            refused: failed,
            literal_positions: QueryNumber::from(tally.literal_positions),
            distinct_pairs: QueryNumber::from(tally.distinct_pairs),
            certified: QueryNumber::from(tally.certified),
            bound_proofs: QueryNumber::from(tally.bound_proofs),
            empty: QueryNumber::from(tally.empty),
            requirement_programs: QueryNumber::from(tally.requirement_programs),
            requirement_bindings: QueryNumber::from(tally.requirement_bindings),
            visit_projects: QueryNumber::from(tally.visit_projects),
            reused_binding_entries: QueryNumber::from(tally.reused_binding_entries),
            bulk_screen_files: QueryNumber::from(tally.bulk_screen_files),
            step_runs: QueryNumber::from(tally.step_runs),
            nodes_made: QueryNumber::from(tally.nodes_made),
            reasons,
        })
    }
}

impl From<CachePersistence> for Boundary<QueryCachePersistence> {
    fn from(value: CachePersistence) -> Self {
        Self(match value {
            CachePersistence::Active => QueryCachePersistence::Active,
            CachePersistence::Discard => QueryCachePersistence::Discard,
        })
    }
}

impl From<KeptEntry> for Boundary<QueryKeptScope> {
    fn from(value: KeptEntry) -> Self {
        Self(QueryKeptScope {
            key: QueryScopeKey(value.key.into()),
            payload: Bytes::from(value.scope.whole.as_ref().to_vec()),
        })
    }
}

impl From<QueryKeptScope> for KeptEntry {
    fn from(value: QueryKeptScope) -> Self {
        Self {
            key: KeptKey::from(value.key.0),
            scope: KeptScope {
                whole: KeptRecord::from(value.payload.as_ref().to_vec()),
            },
        }
    }
}

impl From<Vec<QueryKeptScope>> for Kept {
    fn from(scopes: Vec<QueryKeptScope>) -> Self {
        Self {
            scopes: scopes.into_iter().map(KeptEntry::from).collect(),
        }
    }
}

impl From<UnclaimedFiles> for UnclaimedPolicy {
    fn from(value: UnclaimedFiles) -> Self {
        match value {
            UnclaimedFiles::Ignore => Self::Ignore,
            UnclaimedFiles::Report => Self::Report,
        }
    }
}

impl From<QueryFlag> for FlagState {
    fn from(value: QueryFlag) -> Self {
        match value {
            QueryFlag::Raised => Self::Raised,
            QueryFlag::Lowered => Self::Lowered,
        }
    }
}

impl From<FlagState> for Boundary<QueryFlag> {
    fn from(value: FlagState) -> Self {
        Self(match value {
            FlagState::Raised => QueryFlag::Raised,
            FlagState::Lowered => QueryFlag::Lowered,
        })
    }
}

impl From<NodeFile> for Boundary<QueryNodeFile> {
    fn from(value: NodeFile) -> Self {
        Self(match value {
            NodeFile::Known(path) => QueryNodeFile::Known(path),
            NodeFile::Unknown => QueryNodeFile::Unknown,
        })
    }
}

impl From<CellNode> for Boundary<QueryNode> {
    fn from(value: CellNode) -> Self {
        Self(QueryNode {
            id: value.id,
            file: Boundary::from(value.file).0,
        })
    }
}

impl From<DecodedCell> for Boundary<QueryCell> {
    fn from(value: DecodedCell) -> Self {
        Self(match value {
            DecodedCell::File(path) => QueryCell::File(path),
            DecodedCell::Node(node) => QueryCell::Node(Boundary::from(node).0),
            DecodedCell::Span(span) => QueryCell::Span(span),
            DecodedCell::Symbol(sym) => QueryCell::Symbol(QueryValueText(sym.0.into_string())),
            DecodedCell::Number(num) => QueryCell::Number(QueryNumber(i64::from(num))),
            DecodedCell::Flag(flag) => QueryCell::Flag(Boundary::from(flag).0),
        })
    }
}

impl From<Slot> for Boundary<QuerySlot> {
    fn from(value: Slot) -> Self {
        Self(match value {
            Slot::Value(cell) => QuerySlot::Value(Boundary::from(cell).0),
            Slot::Nothing => QuerySlot::Nothing,
        })
    }
}

impl From<EmittedColumn> for Boundary<QueryColumn> {
    fn from(value: EmittedColumn) -> Self {
        Self(QueryColumn {
            name: value.name,
            value: Boundary::from(value.value).0,
        })
    }
}

impl From<EmittedRow> for Boundary<QueryRow> {
    fn from(value: EmittedRow) -> Self {
        Self(QueryRow {
            rule_id: value.rule,
            subject: Boundary::from(value.subject).0,
            dedup_key: value
                .key
                .0
                .into_iter()
                .map(|slot| Boundary::from(slot).0)
                .collect(),
            location: value.place,
            values: value
                .columns
                .into_iter()
                .map(|col| Boundary::from(col).0)
                .collect(),
        })
    }
}

impl From<SkipReason> for Boundary<QuerySkipReason> {
    fn from(value: SkipReason) -> Self {
        Self(match value {
            SkipReason::SyntaxError => QuerySkipReason::SyntaxError,
            SkipReason::UnclaimedLanguage => QuerySkipReason::UnclaimedLanguage,
            SkipReason::ExcludedByGlob => QuerySkipReason::ExcludedByGlob,
            SkipReason::Other(detail) => {
                QuerySkipReason::Other(QueryDiagnostic(detail.as_ref().to_owned()))
            }
        })
    }
}

impl From<Skipped> for Boundary<QuerySkipped> {
    fn from(value: Skipped) -> Self {
        Self(QuerySkipped {
            rule_id: value.rule,
            file: value.path,
            cause: Boundary::from(value.reason).0,
        })
    }
}

impl From<Unknown> for Boundary<QueryUnknown> {
    fn from(value: Unknown) -> Self {
        Self(QueryUnknown {
            rule_id: value.rule,
            file: value.path,
            detail: QueryDiagnostic(value.explanation.as_ref().to_owned()),
        })
    }
}

impl From<MaxRows> for RowLimit {
    fn from(value: MaxRows) -> Self {
        Self(value.0)
    }
}

impl From<TabularRow> for Boundary<QueryTableRow> {
    fn from(value: TabularRow) -> Self {
        Self(QueryTableRow {
            cells: value
                .cells
                .into_iter()
                .map(|slot| Boundary::from(slot).0)
                .collect(),
        })
    }
}

impl From<ExecutableMode> for FileExecutable {
    fn from(value: ExecutableMode) -> Self {
        match value {
            ExecutableMode::PosixExecutable => Self::PosixExecutable,
            ExecutableMode::PosixNotExecutable => Self::PosixNotExecutable,
            ExecutableMode::Unknown => Self::Unknown,
            ExecutableMode::Unsupported => Self::Unsupported,
        }
    }
}

impl From<MemoryFile> for CorpusFile {
    fn from(value: MemoryFile) -> Self {
        Self {
            path: value.path,
            bytes: OwnedFileBytes::from(Vec::<u8>::from(value.data)),
            executable: FileExecutable::from(value.permission),
        }
    }
}

impl From<Unread> for Boundary<UnreadFile> {
    fn from(value: Unread) -> Self {
        Self(UnreadFile {
            path: value.path,
            reason: QueryDiagnostic(String::from(value.reason)),
        })
    }
}

impl From<InlineSource> for CaseSource {
    fn from(value: InlineSource) -> Self {
        Self {
            path: value.path,
            text: SourceText(value.source.0),
            executable: FileExecutable::from(value.permission),
        }
    }
}

impl From<DiskListing> for CorpusListing {
    fn from(value: DiskListing) -> Self {
        match value {
            DiskListing::Walked => Self::Walked,
            DiskListing::Listed(paths) => Self::Listed(PathList::from(paths)),
        }
    }
}

impl From<QueryCorpus> for Corpus {
    fn from(value: QueryCorpus) -> Self {
        match value {
            QueryCorpus::Given(sources) => {
                Self::Given(sources.into_iter().map(CaseSource::from).collect())
            }
            QueryCorpus::Disk(listing) => Self::Disk(CorpusListing::from(listing)),
        }
    }
}

impl From<ProjectRepository> for RepositorySource {
    fn from(value: ProjectRepository) -> Self {
        match value {
            ProjectRepository::FromCorpus => Self::FromCorpus,
            ProjectRepository::Given => Self::Given,
            ProjectRepository::Disk(path) => Self::Disk(path),
        }
    }
}

impl From<ProjectInventory> for ClosedInventory {
    fn from(value: ProjectInventory) -> Self {
        match value {
            ProjectInventory::FromCorpus => Self::FromCorpus,
            ProjectInventory::Listed(paths) => Self::Listed(PathList::from(paths)),
        }
    }
}

impl From<QueryProjectAuthority> for ProjectAuthorityInputs {
    fn from(value: QueryProjectAuthority) -> Self {
        Self {
            repository: RepositorySource::from(value.repository),
            inventory: ClosedInventory::from(value.inventory),
        }
    }
}

impl From<QueryLanguage> for SourceLanguage {
    fn from(value: QueryLanguage) -> Self {
        match value {
            QueryLanguage::Recognized => Self::Recognized,
            QueryLanguage::Named(name) => Self::Named(name),
        }
    }
}

impl From<RuleApplicability> for QueryApplicability {
    fn from(value: RuleApplicability) -> Self {
        match value {
            RuleApplicability::Always => Self::Always,
            RuleApplicability::AcceptedSyntax => Self::AcceptedSyntax,
        }
    }
}

impl From<RuleParameterCell> for ParameterCell {
    fn from(value: RuleParameterCell) -> Self {
        match value {
            RuleParameterCell::Text(text) => Self::Text(ParameterText(text.0)),
            RuleParameterCell::Number(num) => Self::Number(ParameterNumber(num.0)),
            RuleParameterCell::Flag(flag) => Self::Flag(FlagState::from(flag)),
        }
    }
}

impl From<RuleParameter> for ParameterValue {
    fn from(value: RuleParameter) -> Self {
        match value {
            RuleParameter::Flag(flag) => Self::Flag(FlagState::from(flag)),
            RuleParameter::Number(num) => Self::Number(ParameterNumber(num.0)),
            RuleParameter::Text(text) => Self::Text(ParameterText(text.0)),
            RuleParameter::Numbers(nums) => Self::Numbers(ParameterNumbers(
                nums.into_iter().map(|num| ParameterNumber(num.0)).collect(),
            )),
            RuleParameter::Texts(texts) => Self::Texts(
                texts
                    .into_iter()
                    .map(|text| ParameterText(text.0))
                    .collect(),
            ),
            RuleParameter::TextSets(sets) => Self::TextSets(
                sets.into_iter()
                    .map(|set| set.into_iter().map(|text| ParameterText(text.0)).collect())
                    .collect(),
            ),
            RuleParameter::Tables(tables) => Self::Tables(
                tables
                    .into_iter()
                    .map(|entries| ParameterTable {
                        entries: entries
                            .into_iter()
                            .map(|(col, cell)| (col, ParameterCell::from(cell)))
                            .collect(),
                    })
                    .collect(),
            ),
        }
    }
}

impl From<RuleProducers> for ProducerSelection {
    fn from(value: RuleProducers) -> Self {
        match value {
            RuleProducers::All => Self::All,
            RuleProducers::Named(ids) => Self::Named(ids),
        }
    }
}

impl From<RuleObservation> for ObservationBinding {
    fn from(value: RuleObservation) -> Self {
        Self {
            name: value.alias,
            output: value.producer_output,
            columns: value.columns,
            producers: ProducerSelection::from(value.producers),
        }
    }
}

impl From<QueryRule> for NamedQuery {
    fn from(value: QueryRule) -> Self {
        Self {
            observations: value
                .observations
                .into_iter()
                .map(ObservationBinding::from)
                .collect(),
            query: value.query,
            applicability: QueryApplicability::from(value.applicability),
            parameters: value
                .parameters
                .into_iter()
                .map(|(name, param)| (name, ParameterValue::from(param)))
                .collect(),
            include: value
                .path_filter
                .include
                .into_iter()
                .map(|glob| Glob(glob.0))
                .collect(),
            exclude: value
                .path_filter
                .exclude
                .into_iter()
                .map(|glob| Glob(glob.0))
                .collect(),
        }
    }
}

impl From<QueryHostCell> for HostCell {
    fn from(value: QueryHostCell) -> Self {
        match value {
            QueryHostCell::File(path) => Self::File(path),
            QueryHostCell::Text(text) => Self::Text(HostText(text.0)),
            QueryHostCell::Number(num) => Self::Number(HostNumber(num.0)),
        }
    }
}

impl From<QueryHostRow> for HostRow {
    fn from(value: QueryHostRow) -> Self {
        Self {
            cells: value.cells.into_iter().map(HostCell::from).collect(),
        }
    }
}

impl From<QueryHostTable> for HostRelation {
    fn from(value: QueryHostTable) -> Self {
        Self {
            name: value.relation,
            columns: value.schema,
            rows: value.records.into_iter().map(HostRow::from).collect(),
        }
    }
}

impl From<BatchQueryRequest> for CorpusQueryRequest {
    fn from(value: BatchQueryRequest) -> Self {
        Self {
            project_inputs: ProjectAuthorityInputs::from(value.project.authority),
            given_project_inventory: value.project.given_inventory,
            source_language: SourceLanguage::from(value.language),
            root: value.root,
            project_search_scope: value.project.search_scope,
            rules: value
                .rules
                .into_iter()
                .map(|(id, rule)| (id, NamedQuery::from(rule)))
                .collect(),
            files: value
                .file_globs
                .into_iter()
                .map(|glob| Glob(glob.0))
                .collect(),
            hosted: value
                .host_tables
                .into_iter()
                .map(HostRelation::from)
                .collect(),
            corpus: Corpus::from(value.corpus),
            beside: value.overlay.into_iter().map(CaseSource::from).collect(),
            row_keeping: None,
            unclaimed: None,
        }
    }
}

impl From<PipelineReport> for Boundary<QueryReport> {
    fn from(value: PipelineReport) -> Self {
        Self(QueryReport {
            rows: value
                .decoded
                .rows
                .into_iter()
                .map(|row| Boundary::from(row).0)
                .collect(),
            unread: value
                .unread
                .into_iter()
                .map(|item| Boundary::from(item).0)
                .collect(),
            unknowns: value
                .decoded
                .unknowns
                .into_iter()
                .map(|item| Boundary::from(item).0)
                .collect(),
            skipped: value
                .decoded
                .skipped
                .into_iter()
                .map(|item| Boundary::from(item).0)
                .collect(),
            round_tally: QueryRoundTally::default(),
        })
    }
}

impl From<PackCacheSelection> for PackCachePolicy {
    fn from(value: PackCacheSelection) -> Self {
        match value {
            PackCacheSelection::Disabled => Self::Disabled,
            PackCacheSelection::Running { directory } => Self::Enabled(PackCacheLocation {
                directory: PackCacheDirectory(directory),
                build: PackBuild::Running,
            }),
            PackCacheSelection::Explicit { directory, build } => Self::Enabled(PackCacheLocation {
                directory: PackCacheDirectory(directory),
                build: PackBuild::Explicit(LoadBuildIdentity(build.0)),
            }),
            PackCacheSelection::Unavailable { directory } => Self::Enabled(PackCacheLocation {
                directory: PackCacheDirectory(directory),
                build: PackBuild::Unavailable,
            }),
        }
    }
}

impl From<RefusalAttribution> for Refusal {
    fn from(value: RefusalAttribution) -> Self {
        match value {
            RefusalAttribution::Spanned(refused) => Self::Spanned(refused),
            RefusalAttribution::Unspanned => Self::Unspanned,
        }
    }
}

/// Direct cache operations bound to one lazy store.
pub struct QueryStore<R, W> {
    /// Access to the current snapshot and its owner.
    pub lookup: R,
    /// Merge new scopes.
    pub keep: W,
}

/// Reads never create a new cache entry.
pub struct QueryLookup<R, B> {
    /// Read the contents.
    pub read: R,
    /// Identify the running build.
    pub identity: B,
}

impl<R, W> Debug for QueryStore<R, W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryStore))
            .finish_non_exhaustive()
    }
}
impl<R, B> Debug for QueryLookup<R, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(QueryLookup))
            .finish_non_exhaustive()
    }
}

/// Shared batch execution and its publication budget.
pub(super) struct QueryExecution<P, B> {
    /// Session pipeline.
    pub(super) pipeline: P,
    /// Publication guard.
    pub(super) budget: B,
}

/// Tabular projection over the selected headings.
pub(super) struct RowProjection<H, D> {
    /// Selected source of column names.
    pub(super) headings: H,
    /// Row decoder.
    pub(super) decode: D,
}

/// Services retained for the lifetime of a query session.
pub(super) struct QueryOperationsReader<E, R> {
    /// Budgeted execution.
    pub(super) execution: E,
    /// Result projection.
    pub(super) rows: R,
}

/// Statically selected collaborators for a budgeted query.
pub(super) trait QueryOperationsServicePort: Send + Sync {
    /// Executes requests in input order.
    type Batch: BatchServicePort;
    /// Guards publication of completed rows.
    type Budget: BudgetServicePort;
    /// Decodes tabular answers.
    type Decoder: DecodeServicePort;
}

/// Memory probe configuration and the effective cap for the session.
pub(crate) struct MemoryPolicy {
    /// Probe policy or a fixed reading.
    pub(crate) memory: SelectedMemory<MemoryBudget>,
    /// Source of the memory cap.
    pub(crate) limit: BudgetLimit,
}
impl From<MemorySelection> for MemoryPolicy {
    fn from(value: MemorySelection) -> Self {
        match value {
            MemorySelection::SysinfoUnbounded => Self {
                memory: SelectedMemory::Port(MemoryBudget::Unbounded),
                limit: BudgetLimit::Fixed(MemoryBytes::from(u64::MAX)),
            },
            MemorySelection::SysinfoMachine => Self {
                memory: SelectedMemory::Port(MemoryBudget::Machine),
                limit: BudgetLimit::Probed,
            },
            MemorySelection::SysinfoBytes(bytes) => Self {
                memory: SelectedMemory::Port(MemoryBudget::Bytes(MemoryBytes::from(bytes.0))),
                limit: BudgetLimit::Fixed(MemoryBytes::from(bytes.0)),
            },
            MemorySelection::SysinfoFractionBps(bps) => Self {
                memory: SelectedMemory::Port(MemoryBudget::FractionOfTotal(
                    BudgetBasisPoints::from(bps.0),
                )),
                limit: BudgetLimit::Probed,
            },
            MemorySelection::Fixed { budget, resident } => Self {
                memory: SelectedMemory::Fixed {
                    budget: budget
                        .map(|n| MemoryBytes::from(n.0))
                        .map_err(|err| MemoryFailure::from(err.0)),
                    resident: resident
                        .map(|n| MemoryBytes::from(n.0))
                        .map_err(|err| MemoryFailure::from(err.0)),
                },
                limit: BudgetLimit::Probed,
            },
        }
    }
}

impl From<ClosedWorkersLimit> for ShardCap {
    fn from(value: ClosedWorkersLimit) -> Self {
        match value {
            ClosedWorkersLimit::Capped(workers) => {
                ShardCap::Max(ShardCount::from(workers.0.max(1_u32)))
            }
            ClosedWorkersLimit::SchedulerWidth => ShardCap::Unlimited,
        }
    }
}

/// Retention policy resolved from the public cache configuration.
pub(crate) enum CachePolicy {
    /// No persistent entries.
    Discard,
    /// In-process findings.
    Memory,
    /// File-backed store and build identity.
    File(CacheLocation),
}
impl From<CacheSelection> for CachePolicy {
    fn from(value: CacheSelection) -> Self {
        match value {
            CacheSelection::Discard => Self::Discard,
            CacheSelection::Memory => Self::Memory,
            CacheSelection::FileRunning { directory } => Self::File(CacheLocation {
                directory: CacheDirectory(directory),
                build: CacheBuild::Running,
            }),
            CacheSelection::FileExplicit { directory, build } => Self::File(CacheLocation {
                directory: CacheDirectory(directory),
                build: CacheBuild::Explicit(BuildIdentity::from(build.0)),
            }),
            CacheSelection::FileUnavailable { directory, failure } => Self::File(CacheLocation {
                directory: CacheDirectory(directory),
                build: CacheBuild::Unavailable(CacheFailure::from(failure.0)),
            }),
        }
    }
}
/// Maps a domain `.ryopack` framing fault into its outbound load equivalent.
impl From<PackFrameFault> for LoadPackFault {
    fn from(fault: PackFrameFault) -> Self {
        match fault {
            PackFrameFault::InvalidOrdinal => LoadPackFault::InvalidOrdinal,
            PackFrameFault::SnapshotRefused => LoadPackFault::SnapshotRefused,
            PackFrameFault::InvalidHeader => LoadPackFault::InvalidHeader,
            PackFrameFault::Truncated => LoadPackFault::Truncated,
            PackFrameFault::InvalidUtf8 => LoadPackFault::InvalidUtf8,
            PackFrameFault::BuildMismatch => LoadPackFault::BuildMismatch,
            PackFrameFault::KeyMismatch => LoadPackFault::KeyMismatch,
            PackFrameFault::InvalidPayload => LoadPackFault::InvalidPayload,
            PackFrameFault::InvalidDomain => LoadPackFault::InvalidDomain,
        }
    }
}
