// ignore: idiomatic.arch/file-length - Nine-step query execution pipeline owns all inherent &self orchestration methods and PipelineService collaborators in one nu-hex service module (clippy::multiple_inherent_impl forbids splitting inherent impls across files).

//! Nine-step query execution pipeline (`PipelineService<E>`) owning bounded `SessionCache`,
//! `OverlayProject`, `PhysicalProject`, and full scan/cross-file/cache orchestration.

use super::constants::{
    CROSS_FILE_FAILED_MESSAGE, MAX_SCAN_SHARDS, MISSING_PROGRAMS_MESSAGE, MISSING_RESULT_MESSAGE,
    MISSING_SOURCE_MESSAGE, RECOGNIZED_LANGUAGE_SEED, ROOT_NOT_DIR_MESSAGE, SESSION_CACHE,
};
use super::errors::PipelineError;
use super::types::{
    CachedAdmission, CaseSource, Corpus, CorpusQueryRequest, QueryCount, QueryOutcome, QueryPoint,
    QueryReport, SessionCache, Unread,
};
use crate::domain::admit::errors::AdmitError;
use crate::domain::admit::service::{
    assign_rule_ordinals, classify_rule_refusal, parameter_value_to_constant,
    partition_compatible_groups, resolve_observations, resolve_source_language,
    validate_host_relations,
};
use crate::domain::admit::types::{
    AdmittedRuleSpec, CompatibleGroup, PatternSpelling, QueryApplicability, RefusalDisposition,
    ResolvedSourceLanguage, SlotHosted, SlotIndex, SourceLanguage,
};
use crate::domain::answer_codec::service::{
    decode_payload, derive_file_key, derive_scope_key, digest_bytes, encode_payload,
};
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, EncodedSlice, ExecutableFlagTag, FileKeySeed, FileModeBits,
    ScopeKeySeed, ScopeLanguageSeed, ScopePayload, ScopeRuleSeed, SeedText, UnreadRecord,
};
use crate::domain::decode::service::{
    append_cross_file_extras, decode_empty_answer, decode_rows_answer, decode_syntax_rejected,
};
use crate::domain::route::service::{build_request_hosts, merge_overlays, pack_shards};
use crate::domain::route::types::{
    BindingCount, ByteLength, FileIndex, OverlayEntry, RequestHosts, RouteFile, Shard, ShardBudget,
};
use crate::outbound::cache::interface::CachePort;
use crate::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope, ScopeIndex};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusPort;
use crate::outbound::corpus::types::{
    CorpusEntry, CorpusInput, CorpusInventory, DiskMode, FileExecutable, FileOrigin,
    OwnedCorpusEntry, ReadFailure, RepositorySource, RootState,
};
use crate::outbound::load::interface::LoadPort;
use crate::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use crate::outbound::path_globs::interface::PathGlobsPort;
use crate::outbound::path_globs::types::GlobPathOrdinal;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::interface::RefusalPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::interface::SchedulerPort;
use crate::outbound::session_report::interface::SessionReportPort;
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
use core::fmt;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::{
    AbsentWord, Availability, BindingLayout, BindingPlace, ClosedPopulations, ClosedRule,
    CrossFile, CrossFileError, CrossFileRequest, CrossFileRun, EnabledRule, EnabledRules,
    ExecutablePermission as EngineExecutable, FileAnswers, FileBytes as EngineFileBytes,
    FileLanguage, FileRead, Handover, Handovers, HostSource, InputReadFailure, JobRules,
    ManifestRole, Numbering, Offered, ProjectAuthority, ProjectInputs, ProjectNotes,
    ProjectPopulation, ProjectRoot, RelationOffer, RequestFile, RequestPlace, RowKeeping,
    RuleAnswer, RuleOutcome, Scan, ScanBinding, ScanCounters, ScanFile, ScanInputs, ScanLanguage,
    ScanLoad, ScanTarget, ScanWorkers, ScreenLanguage, ScreenRequirements, Selection, SyntaxGate,
    TransferVocabulary, WorkerState as _,
};
use ryo_language::{
    Coverage, EntryObservation, FilePath, FileProject, GivenProjectInventory, LanguageConnection,
    LanguageNaming, LanguageNumber, LanguagePort, ManifestReading, ObservedEntries,
    ObservedEntryState, ProjectInventoryCompleteness, ProjectSearchScope, Recognition, RootPath,
    SourcePath, ToolMessage,
};
use ryo_operators::{PlanNodeId, RuleOrdinal, StepScope};
use ryo_plan::{BindingSlice, ContextObservation, DeclaredShape, RuleCut, RuleId, RuleRole};
use ryo_programs::{
    LinkedLanguage, Parameter, Programs, RelationSupply, Supply, absent_word,
    coverage as program_coverage, hosted as program_hosted, program_cut, program_emit,
    program_plan, symbols as program_symbols,
};
use ryo_relations::{
    Catalog as _, CatalogService, FieldWord, FileId, FixedName, HostedRelation, KindVocabulary,
    KindWord, RelationName,
};
use ryo_ryoql::syntax::service::{
    modules as query_modules, query_source_id_text, root as query_root, root_id as query_root_id,
    sources as catalog_sources,
};
use ryo_ryoql::{QueryModuleCatalog, QueryText, RuleText};
use ryo_table::{ColumnName, Count, NameText, PackTables, Shape, WorkerShare};
use ryo_tree::Presence;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::PoisonError;

/// Collaborator environment binding all static ports, engine services, and measurement kit for
/// [`PipelineService`].
pub trait PipelineEnv: Send + Sync {
    /// Cross-file execution engine.
    type CrossFile: CrossFile<Host = RequestHosts>;
    /// Per-file scan engine sharing the same table store and project population type.
    type Scan: Scan<
            Store = <Self::CrossFile as CrossFile>::Store,
            Host = RequestHosts,
            Project = ProjectPopulation<
                <<Self::CrossFile as CrossFile>::Store as PackTables>::Packed,
                <Self::CrossFile as CrossFile>::Instruments,
                <Self::CrossFile as CrossFile>::Symbols,
            >,
        >;
    /// Linked languages port.
    type Language: LanguagePort;
    /// Rule-group loading port.
    type Load: LoadPort;
    /// Repository file corpus port.
    type Corpus: CorpusPort;
    /// Path glob compiler and matcher port.
    type PathGlobs: PathGlobsPort;
    /// Persistent cross-run findings cache port.
    type Cache: CachePort;
    /// Round measurement tally sink port.
    type SessionReport: SessionReportPort;
    /// Refused-query span attribution port.
    type Refusal: RefusalPort;
    /// Worker pool scheduler port.
    type Scheduler: SchedulerPort;
    /// Measuring kit.
    type Instruments: Instruments;
}

/// All concrete collaborators handed once into [`PipelineService::new`].
pub struct PipelineParts<E: PipelineEnv> {
    /// Per-file scan engine.
    pub scan: E::Scan,
    /// Cross-file evaluation engine.
    pub cross_file: E::CrossFile,
    /// Linked languages.
    pub language: E::Language,
    /// Compatible-group rule loader.
    pub load: E::Load,
    /// Repository file corpus.
    pub corpus: E::Corpus,
    /// Path glob matcher.
    pub path_globs: E::PathGlobs,
    /// Cross-run cache port.
    pub cache: E::Cache,
    /// Per-round tally reporter.
    pub session_report: E::SessionReport,
    /// Refused-query attribution port.
    pub refusal: E::Refusal,
    /// Worker scheduler.
    pub scheduler: E::Scheduler,
    /// Measuring kit.
    pub instruments: E::Instruments,
}

impl<E> fmt::Debug for PipelineParts<E>
where
    E: PipelineEnv,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(PipelineParts))
            .finish_non_exhaustive()
    }
}

/// Application service owning the nine-step query execution pipeline and bounded [`SessionCache`].
pub struct PipelineService<E>
where
    E: PipelineEnv,
{
    /// Injected ports and engine services.
    parts: PipelineParts<E>,
    /// Owned bounded in-session admission cache (`SESSION_CACHE` cap).
    session: SessionCache,
}

impl<E> fmt::Debug for PipelineService<E>
where
    E: PipelineEnv,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(PipelineService))
            .finish_non_exhaustive()
    }
}

/// Whether physical disk observation via `CorpusPort` is allowed for a request slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiskAccess {
    /// Request reads from disk through `CorpusPort`.
    Permitted,
    /// Request is backed exclusively by in-memory `Given` sources.
    GivenOnly,
}

/// Distinguishes missing files from unreadable/unstable/oversized files on a failed read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadFailureKind {
    /// File was absent when read.
    Missing,
    /// File existed or could not be read cleanly.
    Unreadable,
}

/// Recorded failure state for an unread effective file version.
struct HeldReadFailure {
    /// Classification separating missing files from other read failures.
    kind: ReadFailureKind,
    /// Engine-compatible failure wording.
    reason: InputReadFailure,
}

/// Owned file bytes retained across cache key derivation, scan, and cross-file execution.
struct HeldBytes(Vec<u8>);

/// File-project bridge answering overlay and supplied evidence before consulting `CorpusPort`.
struct OverlayProject<'a, C> {
    /// Paths supplied via `given_sources` or `beside` overlays.
    overlay_paths: &'a BTreeSet<FilePath>,
    /// Supplied entry inventory in input order.
    given_inventory: &'a GivenProjectInventory,
    /// Underlying disk corpus port.
    corpus: &'a C,
    /// Search scope declared on the request.
    search_scope: &'a ProjectSearchScope,
    /// Whether physical disk observation is permitted after overlay checks.
    disk_access: DiskAccess,
}

impl<C: CorpusPort> FileProject for OverlayProject<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        if let Some(raw) = path.to_str() {
            let file_path = FilePath::from(raw.to_owned());
            if self.overlay_paths.contains(&file_path) {
                return ObservedEntryState::File;
            }
            let prefix = format!("{raw}/");
            if self
                .overlay_paths
                .iter()
                .any(|candidate| candidate.as_ref().starts_with(prefix.as_str()))
            {
                return ObservedEntryState::Directory;
            }
            if let Some(found) = self
                .given_inventory
                .entries
                .iter()
                .find(|entry| entry.path == file_path)
            {
                return found.state;
            }
        }
        if self.disk_access == DiskAccess::Permitted {
            self.corpus.observe_entry(path)
        } else if self.given_inventory.completeness
            == ProjectInventoryCompleteness::CompleteWithinDeclaredScope
        {
            ObservedEntryState::Missing
        } else {
            ObservedEntryState::Unknown
        }
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        let items = paths
            .iter()
            .map(|path| EntryObservation {
                path: path.clone(),
                state: self.entry(Path::new(path.as_ref())),
            })
            .collect();
        ObservedEntries::new(items)
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        self.search_scope
    }
}

/// File-project bridge consulting `CorpusPort::observe_entry` directly for physical collection.
struct PhysicalProject<'a, C> {
    /// Underlying corpus port.
    corpus: &'a C,
    /// Search scope declared on the request.
    search_scope: &'a ProjectSearchScope,
}

impl<C: CorpusPort> FileProject for PhysicalProject<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        self.corpus.observe_entry(path)
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        let items = paths
            .iter()
            .map(|path| EntryObservation {
                path: path.clone(),
                state: self.entry(Path::new(path.as_ref())),
            })
            .collect();
        ObservedEntries::new(items)
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        self.search_scope
    }
}

/// Prepared language metadata derived once from linked connections for a batch.
struct PreparedLanguage {
    /// Provider name.
    name: SeedText,
    /// Provider build identifier.
    build: SeedText,
    /// Parser configuration identity.
    config: SeedText,
    /// Load-time linked language facts.
    linked: LinkedLanguage,
    /// Static kind spellings for screening.
    kinds: Vec<NameText<'static>>,
    /// Static field spellings for screening.
    fields: Vec<NameText<'static>>,
    /// Offered relation descriptors for screening.
    offers: Vec<RelationOffer>,
}

/// Per-request state collected during step 1 (inventory and overlay resolution).
struct ListedSlot {
    /// Original request slot index.
    slot: ScopeIndex,
    /// Original request moved into execution.
    request: CorpusQueryRequest,
    /// Validated UTF-8 root path.
    root: RootPath,
    /// Effective ordered paths after overlay merge.
    paths: Vec<FilePath>,
    /// Overlay files keyed by path (last writer wins).
    overlays: BTreeMap<FilePath, OverlayEntry>,
    /// Whether files may be read from disk via `CorpusPort`.
    disk_access: DiskAccess,
    /// Unread files reported during walk inventory.
    walk_unread: Vec<Unread>,
    /// Stamped entries from disk walk when available.
    walk_entries: BTreeMap<FilePath, OwnedCorpusEntry>,
}

/// Read state for one effective file version retained across cache lookup, scan, and cross-file.
struct HeldFile {
    /// Repository-relative path.
    path: FilePath,
    /// Optional bytes when successfully read.
    bytes: Option<HeldBytes>,
    /// Failure record if reading failed.
    failure: Option<HeldReadFailure>,
    /// Effective executable permission for the engine.
    executable: EngineExecutable,
    /// Native mode bits for cache key derivation.
    mode_bits: FileModeBits,
    /// Executable tag (`0` = no, `1` = yes, `2` = unknown/unsupported).
    executable_tag: ExecutableFlagTag,
    /// Content digest of bytes (empty slice digest if absent).
    content: ContentDigest,
}

/// Compiled include and exclude globs for one rule.
struct RuleGlobs<G> {
    /// Rule-level include globs.
    include: G,
    /// Rule-level exclude globs.
    exclude: G,
}

/// Compiled request-level and per-rule globs for one admitted slot.
struct CompiledSlotGlobs<G> {
    /// Request-level include glob filter.
    request: G,
    /// Per-rule include and exclude glob filters.
    rules: Vec<RuleGlobs<G>>,
}

/// Admitted runnable slot ready for cache lookup, rule loading, and scanning.
struct AdmittedSlot<G> {
    /// Listed slot metadata.
    listed: ListedSlot,
    /// Resolved target language mode.
    source_language: ResolvedSourceLanguage,
    /// Validated host declarations.
    hosted: Vec<HostedRelation>,
    /// Pure rule specs in deterministic `RuleId` order.
    specs: Vec<AdmittedRuleSpec>,
    /// Resolved observation bindings per rule.
    observations: Vec<Vec<ContextObservation>>,
    /// Compiled request-level include glob filter.
    request_globs: G,
    /// Compiled per-rule include and exclude filters.
    rule_globs: Vec<RuleGlobs<G>>,
    /// Retained effective file versions for this slot.
    files: Vec<HeldFile>,
    /// Derived scope key for `CachePort`.
    scope_key: KeptKey,
}

/// Loaded rule group paired with its resident `Programs` and `ScreenRequirements`.
struct LoadedGroupState {
    /// Loaded programs.
    programs: Programs,
    /// Screen requirements retained beside `programs`.
    requirements: ScreenRequirements,
}

/// Pair of request slot index and its computed query answer or error.
struct SlotAnswer {
    /// Original request slot index.
    slot: ScopeIndex,
    /// Completed report or pipeline error.
    answer: Result<QueryReport, PipelineError>,
}

/// Output of steps 2 through 8 returned from `SchedulerPort::on_owner`.
struct RunnableBatchOutput {
    /// Answers for every runnable slot.
    answers: Vec<SlotAnswer>,
    /// Aggregated scan and admission counters.
    counters: BatchCounters,
}

/// One pending slot awaiting `LoadPort::load` paired with its session cache key.
#[derive(Clone, Copy)]
struct PendingAdmission {
    /// Zero-based index inside the pending slot slice.
    pending_index: SlotIndex,
    /// Deterministic admission cache key.
    cache_key: DigestKey,
}

/// Result of resolving cached admissions and loading missing rule groups.
struct LoadedPendingGroups {
    /// Resident programs per pending slot index.
    loaded: Vec<Option<LoadedGroupState>>,
    /// Load-time refusals keyed by pending slot index.
    refusals: BTreeMap<SlotIndex, PipelineError>,
}

/// Selected file indices for one rule after evaluating request and rule globs.
struct SelectedRuleFiles {
    /// File indices visible to the rule.
    files: BTreeSet<FileIndex>,
}

/// Per-file enabled rules paired with packed worker shards.
struct RoutedShards {
    /// Enabled rule bindings for each file ordinal.
    enabled_per_file: Vec<Vec<EnabledRule>>,
    /// Deterministic weighted worker shards.
    shards: Vec<Shard>,
}

/// Unpacked inventory paths, walk unreadables, and stamped entries.
struct ExtractedInventory {
    /// Base repository paths in walk or listed order.
    paths: Vec<FilePath>,
    /// Files reported unread during inventory collection.
    unread: Vec<Unread>,
    /// Stamped entries indexed by path.
    entries: BTreeMap<FilePath, OwnedCorpusEntry>,
}

/// Final ordered results and successful report count produced by step 9.
struct FinalizedBatch {
    /// Results in original request order.
    results: Vec<Result<QueryReport, PipelineError>>,
    /// Count of successful reports.
    ok_reports: Count,
}

/// Owned rule packs paired with their validated host declarations for one load group.
struct OwnedRuleGroup<'a> {
    /// Distinct module-catalog packs inside this group.
    packs: Vec<OwnedRulePack>,
    /// Validated host relation declarations shared by the group.
    hosted: &'a [HostedRelation],
}

/// Per-file rule outcomes emitted by a scan worker.
struct FileOutcomes<S: ryo_table::Tables> {
    /// Zero-based file ordinal within the slot.
    file_index: FileIndex,
    /// Rule outcomes produced for this file.
    outcomes: Vec<RuleOutcome<S>>,
}

/// Aggregated outcomes and worker handovers produced by parallel scan shards.
struct ScanShardOutputs<S: ryo_table::Tables> {
    /// All per-file outcomes sorted by file index.
    file_outcomes: Vec<FileOutcomes<S>>,
    /// Sealed worker handovers for cross-file evaluation.
    handovers: Vec<Handover<S>>,
}

/// Output of one worker shard: file outcomes, sealed handover, and scan counters.
struct ShardWorkerResult<S: ryo_table::Tables> {
    /// Per-file outcomes collected by this worker.
    file_outcomes: Vec<FileOutcomes<S>>,
    /// Sealed worker handover.
    handover: Handover<S>,
    /// Accumulated scan counters for this shard.
    counters: ScanCounters,
}

/// Converts an outbound [`FileExecutable`] into the engine's binary permission flag.
const fn to_engine_executable(permission: FileExecutable) -> EngineExecutable {
    match permission {
        FileExecutable::PosixExecutable => EngineExecutable::Executable,
        FileExecutable::PosixNotExecutable
        | FileExecutable::Unknown
        | FileExecutable::Unsupported => EngineExecutable::NotExecutable,
    }
}

/// Converts an outbound [`FileExecutable`] to its cache-key discriminant tag.
const fn executable_tag(permission: FileExecutable) -> ExecutableFlagTag {
    match permission {
        FileExecutable::PosixNotExecutable => ExecutableFlagTag(0_u8),
        FileExecutable::PosixExecutable => ExecutableFlagTag(1_u8),
        FileExecutable::Unknown | FileExecutable::Unsupported => ExecutableFlagTag(2_u8),
    }
}

/// Converts a [`CaseSource`] into a pure domain [`OverlayEntry`].
fn case_to_overlay(source: &CaseSource) -> OverlayEntry {
    OverlayEntry {
        overlay_path: source.path.clone(),
        source: source.text.clone(),
        permission: to_engine_executable(source.executable),
    }
}

/// Maps a pure [`AdmitError`] into a [`PipelineError`].
fn admit_to_pipeline_error(error: AdmitError) -> PipelineError {
    match error {
        AdmitError::DuplicateHostRelation { name } => PipelineError::DuplicateHostRelation { name },
        AdmitError::HostRowWidth {
            relation,
            row,
            expected,
            given,
        } => PipelineError::HostRowWidth {
            relation,
            row,
            expected,
            given,
        },
        AdmitError::HostCellKind {
            relation,
            row,
            column,
            expected,
        } => PipelineError::HostCellKind {
            relation,
            row,
            column,
            expected,
        },
        AdmitError::ObservationBindings { reason } => PipelineError::ObservationBindings {
            reason: Message::from(String::from(reason)),
        },
        AdmitError::SourceLanguage { name } => PipelineError::SourceLanguage { name },
    }
}

/// Looks up a cached [`Programs`] entry by digest key in [`SessionCache`].
pub(crate) fn session_cache_get(cache: &SessionCache, key: DigestKey) -> Option<Programs> {
    let guard = cache.state.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .entries
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.programs.clone())
}

/// Inserts a loaded [`Programs`] into [`SessionCache`], evicting the oldest entry at
/// [`SESSION_CACHE`] capacity.
pub(crate) fn session_cache_put(cache: &SessionCache, key: DigestKey, programs: Programs) {
    let mut guard = cache.state.lock().unwrap_or_else(PoisonError::into_inner);
    guard.entries.retain(|entry| entry.key != key);
    if guard.entries.len() >= SESSION_CACHE {
        let _evicted = guard.entries.pop_front();
    }
    guard.entries.push_back(CachedAdmission { key, programs });
}

/// Returns the current number of entries held in [`SessionCache`].
#[cfg(test)]
pub(crate) fn session_cache_len(cache: &SessionCache) -> Count {
    Count::from(
        cache
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .len(),
    )
}

/// Computes a deterministic digest over a [`QueryModuleCatalog`]'s ordered source contents.
fn catalog_digest(catalog: &QueryModuleCatalog) -> ContentDigest {
    let mut buf = Vec::new();
    for source in catalog_sources(catalog) {
        let id_str: &str = query_source_id_text(source.id).into();
        let text_str: &str = source.text.into();
        let id_len = u64::try_from(id_str.len()).unwrap_or(u64::MAX);
        buf.extend_from_slice(&id_len.to_le_bytes());
        buf.extend_from_slice(id_str.as_bytes());
        let text_len = u64::try_from(text_str.len()).unwrap_or(u64::MAX);
        buf.extend_from_slice(&text_len.to_le_bytes());
        buf.extend_from_slice(text_str.as_bytes());
    }
    digest_bytes(EncodedSlice(&buf))
}

/// Computes a deterministic digest for a rule's parameter bindings and applicability.
fn rule_params_digest(spec: &AdmittedRuleSpec) -> ContentDigest {
    let mut buf = Vec::new();
    buf.push(match spec.applicability {
        QueryApplicability::Always => 0_u8,
        QueryApplicability::AcceptedSyntax => 1_u8,
    });
    for (name, value) in &spec.parameters {
        let name_bytes = name.as_ref().as_bytes();
        let name_len = u64::try_from(name_bytes.len()).unwrap_or(u64::MAX);
        buf.extend_from_slice(&name_len.to_le_bytes());
        buf.extend_from_slice(name_bytes);
        let rendered = format!("{value:?}");
        let val_len = u64::try_from(rendered.len()).unwrap_or(u64::MAX);
        buf.extend_from_slice(&val_len.to_le_bytes());
        buf.extend_from_slice(rendered.as_bytes());
    }
    for pat in &spec.include_patterns {
        buf.push(1_u8);
        buf.extend_from_slice(pat.as_ref().as_bytes());
    }
    for pat in &spec.exclude_patterns {
        buf.push(2_u8);
        buf.extend_from_slice(pat.as_ref().as_bytes());
    }
    digest_bytes(EncodedSlice(&buf))
}

/// Builds prepared language metadata from linked [`LanguageConnection`]s.
fn prepare_languages(connections: &[LanguageConnection]) -> Vec<PreparedLanguage> {
    let mut prepared = Vec::with_capacity(connections.len());
    for connection in connections {
        let walk = connection.walk();
        let vocab = walk.vocabulary();
        let kinds_vocab = KindVocabulary {
            language: connection.name().clone(),
            kinds: vocab
                .kinds
                .0
                .iter()
                .map(|word| KindWord::from(<&str>::from(*word).to_owned()))
                .collect(),
            fields: vocab
                .fields
                .0
                .iter()
                .map(|word| FieldWord::from(<&str>::from(*word).to_owned()))
                .collect(),
            fixed: vocab
                .fixed
                .0
                .iter()
                .map(|word| FixedName::from(<&str>::from(*word).to_owned()))
                .collect(),
        };
        let projections = walk.projections();
        let mut supplies = Vec::new();
        let mut offers = Vec::new();
        for &relation in CatalogService.all() {
            let coverage = walk.coverage(relation);
            let supply = if projections.contains(&relation) {
                Supply::Tree
            } else {
                match coverage {
                    Coverage::Answers => Supply::Filled,
                    Coverage::Absent(_) | Coverage::Elsewhere => Supply::Unavailable,
                }
            };
            supplies.push(RelationSupply { relation, supply });
            let availability = match coverage {
                Coverage::Answers => Availability::Available,
                Coverage::Absent(_) | Coverage::Elsewhere => Availability::Unavailable,
            };
            offers.push(RelationOffer {
                relation,
                offered: Offered {
                    numbered: Numbering::Numbered,
                    expands: walk.includes_expansions(relation),
                    available: availability,
                    absent: Presence::Absent,
                },
            });
        }
        let declares: Vec<DeclaredShape> = walk
            .named_declarations()
            .iter()
            .map(|decl| DeclaredShape {
                name: RelationName::from(<&str>::from(decl.name).to_owned()),
                shape: Shape::from(
                    decl.columns
                        .iter()
                        .map(|col| ryo_table::ShapeColumn {
                            name: ColumnName::from(<&str>::from(col.name).to_owned()),
                            kind: col.kind,
                        })
                        .collect::<Vec<_>>(),
                ),
            })
            .collect();
        let config_str: &str = walk.configuration_identity().into();
        prepared.push(PreparedLanguage {
            name: SeedText::from(connection.name().as_ref()),
            build: SeedText::from(connection.build().as_ref()),
            config: SeedText::from(config_str),
            linked: LinkedLanguage {
                vocabulary: kinds_vocab,
                supplies,
                declares,
            },
            kinds: vocab.kinds.0.clone(),
            fields: vocab.fields.0.clone(),
            offers,
        });
    }
    prepared
}

/// Computes a deterministic admission cache key for one compatible group's rule pack.
fn group_admission_key(
    specs: &[AdmittedRuleSpec],
    hosted: &[HostedRelation],
    languages: &[PreparedLanguage],
) -> DigestKey {
    let mut seed = ScopeKeySeed::default();
    for lang in languages {
        seed.languages.push(ScopeLanguageSeed {
            name: lang.name.clone(),
            build: lang.build.clone(),
            configuration: lang.config.clone(),
        });
    }
    for rel in hosted {
        seed.globs.push(SeedText::from(format!("{rel:?}")));
    }
    for spec in specs {
        let root_id: &str = query_source_id_text(query_root_id(&spec.query)).into();
        let root_text: &str = query_root(&spec.query).into();
        seed.rules.push(ScopeRuleSeed {
            id: SeedText::from(spec.id.to_string()),
            root_id: SeedText::from(root_id),
            root_text: SeedText::from(root_text),
            module_digest: catalog_digest(query_modules(&spec.query)),
            params_digest: rule_params_digest(spec),
        });
    }
    derive_scope_key(&seed)
}

/// Recognizes which linked language claims `path` under `source_language`.
fn file_language_for(
    path: SourcePath<'_>,
    source_language: ResolvedSourceLanguage,
    connections: &[LanguageConnection],
) -> FileLanguage {
    match source_language {
        ResolvedSourceLanguage::Fixed(number) => FileLanguage::Claimed(number),
        ResolvedSourceLanguage::Recognized => {
            for (idx, connection) in connections.iter().enumerate() {
                if connection.walk().recognizes(path, LanguageNaming::Detected)
                    == Recognition::Reads
                {
                    let raw = u32::try_from(idx).unwrap_or(u32::MAX);
                    return FileLanguage::Claimed(LanguageNumber::from(raw));
                }
            }
            FileLanguage::Unclaimed
        }
    }
}

/// Converts a decoded [`ScopePayload`] back into a [`QueryReport`].
fn payload_to_report(payload: ScopePayload) -> QueryReport {
    QueryReport {
        rows: payload.emitted_rows,
        unread: payload
            .unread_files
            .into_iter()
            .map(|entry| Unread {
                path: entry.path,
                reason: ReadFailure::from(String::from(entry.failure)),
            })
            .collect(),
        unknowns: payload.partial_unknowns,
        skipped: payload.skipped_rules,
    }
}

/// Converts a completed [`QueryReport`] into a [`ScopePayload`] for cache publication.
fn report_to_payload(report: &QueryReport) -> ScopePayload {
    ScopePayload {
        emitted_rows: report.rows.clone(),
        skipped_rules: report.skipped.clone(),
        partial_unknowns: report.unknowns.clone(),
        unread_files: report
            .unread
            .iter()
            .map(|entry| UnreadRecord {
                path: entry.path.clone(),
                failure: SeedText::from(entry.reason.as_ref()),
            })
            .collect(),
    }
}

impl<E: PipelineEnv> PipelineService<E> {
    /// Builds a [`PipelineService`] from its injected collaborators and initializes its empty
    /// bounded [`SessionCache`].
    #[must_use = "call execute() on the constructed PipelineService"]
    pub fn new(parts: PipelineParts<E>) -> Self {
        Self {
            parts,
            session: SessionCache::default(),
        }
    }

    /// Executes one batch of [`CorpusQueryRequest`]s through the nine-step pipeline, returning one
    /// `Result<QueryReport, PipelineError>` per request in original request order.
    pub fn execute(
        &self,
        requests: Vec<CorpusQueryRequest>,
    ) -> Vec<Result<QueryReport, PipelineError>> {
        if requests.is_empty() {
            return Vec::new();
        }

        let batch_point = PointName::from(QueryPoint::Query);
        let batch_start = self.parts.instruments.enter(batch_point);
        let total_requests = requests.len();
        let total_input_rules: usize = requests.iter().map(|req| req.rules.len()).sum();

        let mut results: Vec<Option<Result<QueryReport, PipelineError>>> =
            core::iter::repeat_with(|| None)
                .take(total_requests)
                .collect();
        let listed_slots = self.collect_listed_slots(requests, &mut results);

        let mut tally = RoundTally {
            calls: Count::from(total_requests),
            requests: Count::from(total_input_rules),
            ..RoundTally::default()
        };

        // Steps 2..8: Dispatch runnable subset on owner worker via SchedulerPort::on_owner.
        if !listed_slots.is_empty() {
            match self
                .parts
                .scheduler
                .on_owner(|| self.run_runnable_batch(listed_slots))
            {
                Ok(batch_output) => {
                    apply_round_counters(&mut tally, &batch_output.counters);
                    for item in batch_output.answers {
                        if let Some(cell) = results.get_mut(usize::from(item.slot)) {
                            *cell = Some(item.answer);
                        }
                    }
                }
                Err(sched_err) => {
                    let msg = Message::from(sched_err.to_string());
                    for cell in &mut results {
                        if cell.is_none() {
                            *cell = Some(Err(PipelineError::Execution {
                                reason: msg.clone(),
                            }));
                        }
                    }
                }
            }
        }

        // Step 9: Finalize ordered outputs, emit RoundTally and EPOCH_COMPLETE.
        let finalized = finalize_batch_results(results, &mut tally);
        self.parts.session_report.round(&tally);
        self.parts
            .instruments
            .outcome(batch_point, OutcomeName::from(QueryOutcome::EpochComplete));
        let counts = [
            MeasurementCount {
                name: CountName::from(QueryCount::RowsIn),
                value: CountAmount::from(u64::try_from(total_requests).unwrap_or(u64::MAX)),
            },
            MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(
                    u64::try_from(usize::from(finalized.ok_reports)).unwrap_or(u64::MAX),
                ),
            },
        ];
        self.parts.instruments.leave(batch_start, &counts);

        finalized.results
    }

    /// Walks or merges each request's inventory on the calling thread, recording immediate
    /// per-slot errors into `results`.
    fn collect_listed_slots(
        &self,
        requests: Vec<CorpusQueryRequest>,
        results: &mut [Option<Result<QueryReport, PipelineError>>],
    ) -> Vec<ListedSlot> {
        let mut listed_slots = Vec::with_capacity(requests.len());
        for (slot, request) in requests.into_iter().enumerate() {
            let Some(root_str) = request.root.to_str() else {
                if let Some(cell) = results.get_mut(slot) {
                    *cell = Some(Err(PipelineError::PathNotText { path: request.root }));
                }
                continue;
            };
            let root = RootPath::from(root_str.to_owned());
            let beside_entries: Vec<OverlayEntry> =
                request.beside.iter().map(case_to_overlay).collect();

            match &request.corpus {
                Corpus::Given(sources) => {
                    let given_entries: Vec<OverlayEntry> =
                        sources.iter().map(case_to_overlay).collect();
                    let merged = merge_overlays(&[], &given_entries, &beside_entries);
                    listed_slots.push(ListedSlot {
                        slot: ScopeIndex::from(slot),
                        request,
                        root,
                        paths: merged.paths,
                        overlays: merged.effective,
                        disk_access: DiskAccess::GivenOnly,
                        walk_unread: Vec::new(),
                        walk_entries: BTreeMap::new(),
                    });
                }
                Corpus::Disk(listing) => match self.parts.corpus.inventory(listing.clone()) {
                    Ok(inventory) => {
                        let extracted = extract_inventory(inventory);
                        let merged = merge_overlays(&extracted.paths, &[], &beside_entries);
                        listed_slots.push(ListedSlot {
                            slot: ScopeIndex::from(slot),
                            request,
                            root,
                            paths: merged.paths,
                            overlays: merged.effective,
                            disk_access: DiskAccess::Permitted,
                            walk_unread: extracted.unread,
                            walk_entries: extracted.entries,
                        });
                    }
                    Err(err) => {
                        if let Some(cell) = results.get_mut(slot) {
                            *cell = Some(Err(PipelineError::Io {
                                what: super::types::Port::Corpus,
                                reason: ReadFailure::from(err.to_string()),
                            }));
                        }
                    }
                },
            }
        }
        listed_slots
    }

    /// Runs steps 2 through 8 on the scheduler's owner thread for the runnable subset.
    fn run_runnable_batch(&self, listed_slots: Vec<ListedSlot>) -> RunnableBatchOutput {
        let connections = self.parts.language.connections();
        let prepared_languages = prepare_languages(connections);
        let mut counters = BatchCounters::default();
        let mut answers: Vec<SlotAnswer> = Vec::with_capacity(listed_slots.len());

        // Step 2a: Admit declarations, observations, globs, and read candidate file versions.
        let mut admitted: Vec<AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>> =
            Vec::with_capacity(listed_slots.len());
        for slot_data in listed_slots {
            let slot_idx = slot_data.slot;
            match self.admit_slot(slot_data, connections, &prepared_languages, &mut counters) {
                Ok(ready) => admitted.push(ready),
                Err(err) => answers.push(SlotAnswer {
                    slot: slot_idx,
                    answer: Err(err),
                }),
            }
        }

        if admitted.is_empty() {
            return RunnableBatchOutput { answers, counters };
        }

        // Step 2b: Open cross-run cache snapshot once for all admitted runnable slots.
        let Some(pending) = self.lookup_kept_slots(admitted, &mut answers) else {
            return RunnableBatchOutput { answers, counters };
        };

        if pending.is_empty() {
            return RunnableBatchOutput { answers, counters };
        }

        // Steps 3..7: Load missing compatible groups, route shards, scan, cross-file, decode.
        let mut pending_entries: Vec<KeptEntry> = Vec::new();
        let computed = self.execute_pending_slots(
            &pending,
            connections,
            &prepared_languages,
            &mut counters,
            &mut pending_entries,
        );
        answers.extend(computed);

        // Step 8: Publish changed scopes once; publication failures never discard computed answers.
        let keep_point = PointName::from(QueryPoint::Keep);
        let keep_start = self.parts.instruments.enter(keep_point);
        let change_count = pending_entries.len();
        if !pending_entries.is_empty() {
            let updates = Kept {
                scopes: pending_entries,
            };
            let _publish_result = self.parts.cache.keep(&updates);
        }
        self.parts.instruments.leave(
            keep_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(change_count).unwrap_or(u64::MAX)),
            }],
        );

        RunnableBatchOutput { answers, counters }
    }

    /// Reads the findings cache once, serves any cached hits into `answers`, and returns the
    /// remaining cache-miss slots.
    fn lookup_kept_slots(
        &self,
        admitted: Vec<AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>>,
        answers: &mut Vec<SlotAnswer>,
    ) -> Option<Vec<AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>>> {
        let kept_point = PointName::from(QueryPoint::Kept);
        let kept_start = self.parts.instruments.enter(kept_point);
        let snapshot = match self.parts.cache.read() {
            Ok(kept) => kept,
            Err(cache_err) => {
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Refused));
                self.parts.instruments.leave(kept_start, &[]);
                let msg = Message::from(cache_err.to_string());
                for item in admitted {
                    answers.push(SlotAnswer {
                        slot: item.listed.slot,
                        answer: Err(PipelineError::Execution {
                            reason: msg.clone(),
                        }),
                    });
                }
                return None;
            }
        };

        let mut pending = Vec::new();
        let mut cache_hits = 0_usize;
        for item in admitted {
            let cached_entry = snapshot
                .scopes
                .iter()
                .rev()
                .find(|entry| entry.key == item.scope_key);
            if let Some(entry) = cached_entry
                && let Ok(payload) = decode_payload(EncodedSlice(entry.scope.whole.as_ref()))
            {
                cache_hits = cache_hits.saturating_add(1_usize);
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Found));
                let mut report = payload_to_report(payload);
                merge_walk_unread(&mut report, &item.listed.walk_unread);
                answers.push(SlotAnswer {
                    slot: item.listed.slot,
                    answer: Ok(report),
                });
            } else {
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Missing));
                pending.push(item);
            }
        }
        self.parts.instruments.leave(
            kept_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(cache_hits).unwrap_or(u64::MAX)),
            }],
        );
        Some(pending)
    }

    /// Admits one listed slot: validates language, host relations, observations, globs, and reads
    /// its effective file versions once to compute its deterministic scope key.
    fn admit_slot(
        &self,
        listed: ListedSlot,
        connections: &[LanguageConnection],
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
    ) -> Result<AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>, PipelineError> {
        let admit_point = PointName::from(QueryPoint::Admit);
        let admit_start = self.parts.instruments.enter(admit_point);

        let source_language =
            match resolve_source_language(&listed.request.source_language, connections) {
                Ok(lang) => lang,
                Err(err) => {
                    self.parts
                        .instruments
                        .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                    self.parts.instruments.leave(admit_start, &[]);
                    return Err(admit_to_pipeline_error(err));
                }
            };

        let hosted = match validate_host_relations(&listed.request.hosted) {
            Ok(rels) => rels,
            Err(err) => {
                self.parts
                    .instruments
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.parts.instruments.leave(admit_start, &[]);
                return Err(admit_to_pipeline_error(err));
            }
        };

        let specs = build_admitted_specs(&listed.request);
        let ordinals = assign_rule_ordinals(&specs);
        let observations = match resolve_observations(&specs, &ordinals) {
            Ok(obs) => obs,
            Err(err) => {
                self.parts
                    .instruments
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.parts.instruments.leave(admit_start, &[]);
                return Err(admit_to_pipeline_error(err));
            }
        };

        let compiled_globs = match self.compile_slot_globs(&listed.request) {
            Ok(globs) => globs,
            Err(err) => {
                self.parts
                    .instruments
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.parts.instruments.leave(admit_start, &[]);
                return Err(err);
            }
        };

        let mut files = Vec::with_capacity(listed.paths.len());
        let mut file_seeds = Vec::with_capacity(listed.paths.len());
        for path in &listed.paths {
            let held = self.read_effective_file(path, &listed, counters);
            file_seeds.push(FileKeySeed {
                path: held.path.clone(),
                mode: held.mode_bits,
                executable: held.executable_tag,
                content: held.content,
            });
            files.push(held);
        }

        let scope_key = compute_scope_key(&listed, &specs, prepared_languages, file_seeds);
        self.parts.instruments.leave(
            admit_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsIn),
                value: CountAmount::from(u64::try_from(specs.len()).unwrap_or(u64::MAX)),
            }],
        );

        Ok(AdmittedSlot {
            listed,
            source_language,
            hosted,
            specs,
            observations,
            request_globs: compiled_globs.request,
            rule_globs: compiled_globs.rules,
            files,
            scope_key,
        })
    }

    /// Compiles request-level and per-rule include/exclude globs via `PathGlobsPort`.
    fn compile_slot_globs(
        &self,
        request: &CorpusQueryRequest,
    ) -> Result<CompiledSlotGlobs<<E::PathGlobs as PathGlobsPort>::Compiled>, PipelineError> {
        let globs_point = PointName::from(QueryPoint::Globs);
        let globs_start = self.parts.instruments.enter(globs_point);
        let request_globs = match self.parts.path_globs.compile(&request.files) {
            Ok(compiled) => compiled,
            Err(err) => {
                self.parts.instruments.leave(globs_start, &[]);
                return Err(PipelineError::Execution {
                    reason: Message::from(err.to_string()),
                });
            }
        };
        let mut rules = Vec::with_capacity(request.rules.len());
        for named in request.rules.values() {
            let include = match self.parts.path_globs.compile(&named.include) {
                Ok(compiled) => compiled,
                Err(err) => {
                    self.parts.instruments.leave(globs_start, &[]);
                    return Err(PipelineError::Execution {
                        reason: Message::from(err.to_string()),
                    });
                }
            };
            let exclude = match self.parts.path_globs.compile(&named.exclude) {
                Ok(compiled) => compiled,
                Err(err) => {
                    self.parts.instruments.leave(globs_start, &[]);
                    return Err(PipelineError::Execution {
                        reason: Message::from(err.to_string()),
                    });
                }
            };
            rules.push(RuleGlobs { include, exclude });
        }
        self.parts.instruments.leave(globs_start, &[]);
        Ok(CompiledSlotGlobs {
            request: request_globs,
            rules,
        })
    }

    /// Reads one effective file version from overlay or `CorpusPort` once and digests its bytes.
    fn read_effective_file(
        &self,
        path: &FilePath,
        listed: &ListedSlot,
        counters: &mut BatchCounters,
    ) -> HeldFile {
        if let Some(overlay) = listed.overlays.get(path) {
            let bytes = overlay.source.as_ref().as_bytes().to_vec();
            let content = digest_bytes(EncodedSlice(&bytes));
            let exec_tag = match overlay.permission {
                EngineExecutable::Executable => ExecutableFlagTag(1_u8),
                EngineExecutable::NotExecutable => ExecutableFlagTag(0_u8),
            };
            return HeldFile {
                path: path.clone(),
                bytes: Some(HeldBytes(bytes)),
                failure: None,
                executable: overlay.permission,
                mode_bits: FileModeBits(0_u32),
                executable_tag: exec_tag,
                content,
            };
        }

        if listed.disk_access == DiskAccess::GivenOnly {
            return HeldFile {
                path: path.clone(),
                bytes: None,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Missing,
                    reason: InputReadFailure::from(MISSING_SOURCE_MESSAGE.to_owned()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: digest_bytes(EncodedSlice(&[])),
            };
        }

        let read_point = PointName::from(QueryPoint::Read);
        let read_start = self.parts.instruments.enter(read_point);
        let entry_ref = listed
            .walk_entries
            .get(path)
            .map_or(CorpusEntry::Listed(path), CorpusEntry::from);
        let read_res = self.parts.corpus.read(entry_ref);
        self.parts.instruments.leave(read_start, &[]);
        counters.reads = Count::from(usize::from(counters.reads).saturating_add(1_usize));

        match read_res {
            Ok(version) => {
                let bytes = version.bytes.as_ref().to_vec();
                let content = digest_bytes(EncodedSlice(&bytes));
                let mode_bits = match version.stamp.origin {
                    FileOrigin::Disk {
                        mode: DiskMode::Posix(bits),
                        ..
                    } => FileModeBits(u32::from(bits)),
                    FileOrigin::Disk {
                        mode: DiskMode::Unsupported,
                        ..
                    }
                    | FileOrigin::Given => FileModeBits(0_u32),
                };
                HeldFile {
                    path: path.clone(),
                    bytes: Some(HeldBytes(bytes)),
                    failure: None,
                    executable: to_engine_executable(version.stamp.executable),
                    mode_bits,
                    executable_tag: executable_tag(version.stamp.executable),
                    content,
                }
            }
            Err(CorpusError::Missing { reason, .. }) => HeldFile {
                path: path.clone(),
                bytes: None,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Missing,
                    reason: InputReadFailure::from(reason),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: digest_bytes(EncodedSlice(&[])),
            },
            Err(
                err @ (CorpusError::Unreadable { .. }
                | CorpusError::Unstable { .. }
                | CorpusError::TooLarge { .. }),
            ) => HeldFile {
                path: path.clone(),
                bytes: None,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Unreadable,
                    reason: InputReadFailure::from(err.to_string()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: digest_bytes(EncodedSlice(&[])),
            },
        }
    }

    /// Loads missing compatible rule groups once, executes scan and cross-file phases, decodes
    /// reports, and emits [`KeptEntry`] updates for cache publication.
    fn execute_pending_slots(
        &self,
        pending: &[AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>],
        connections: &[LanguageConnection],
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
        entries: &mut Vec<KeptEntry>,
    ) -> Vec<SlotAnswer> {
        let mut loaded_groups = self.load_pending_groups(pending, prepared_languages);
        let mut results: Vec<SlotAnswer> = Vec::with_capacity(pending.len());

        // Steps 4..7: Run each surviving pending slot through routing, scanning, cross-file, decode.
        for (pending_idx, slot) in pending.iter().enumerate() {
            let pending_key = SlotIndex::from(pending_idx);
            if let Some(refusal) = loaded_groups.refusals.remove(&pending_key) {
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(refusal),
                });
                continue;
            }
            if slot.specs.is_empty() {
                let mut report = QueryReport::default();
                merge_walk_unread(&mut report, &slot.listed.walk_unread);
                push_kept_entry(slot, &report, entries);
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Ok(report),
                });
                continue;
            }
            let Some(loaded_state) = loaded_groups
                .loaded
                .get(pending_idx)
                .and_then(Option::as_ref)
            else {
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(PipelineError::Execution {
                        reason: Message::from(MISSING_PROGRAMS_MESSAGE),
                    }),
                });
                continue;
            };

            match self.execute_single_slot(
                slot,
                loaded_state,
                connections,
                prepared_languages,
                counters,
            ) {
                Ok(mut report) => {
                    merge_walk_unread(&mut report, &slot.listed.walk_unread);
                    push_kept_entry(slot, &report, entries);
                    results.push(SlotAnswer {
                        slot: slot.listed.slot,
                        answer: Ok(report),
                    });
                }
                Err(err) => results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(err),
                }),
            }
        }

        results
    }

    /// Resolves cached admissions and invokes `LoadPort::load` once for all missing slots.
    fn load_pending_groups(
        &self,
        pending: &[AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>],
        prepared_languages: &[PreparedLanguage],
    ) -> LoadedPendingGroups {
        let slot_hosted: Vec<SlotHosted> = pending
            .iter()
            .enumerate()
            .map(|(idx, slot)| SlotHosted {
                slot: SlotIndex::from(idx),
                hosted: slot.hosted.clone(),
            })
            .collect();
        let groups = partition_compatible_groups(&slot_hosted);
        let linked_languages: Vec<LinkedLanguage> = prepared_languages
            .iter()
            .map(|lang| lang.linked.clone())
            .collect();

        let mut loaded_per_pending: Vec<Option<LoadedGroupState>> =
            core::iter::repeat_with(|| None)
                .take(pending.len())
                .collect();
        let mut missing_indices: Vec<PendingAdmission> = Vec::new();

        for (pending_idx, slot) in pending.iter().enumerate() {
            if slot.specs.is_empty() {
                continue;
            }
            let key = group_admission_key(&slot.specs, &slot.hosted, prepared_languages);
            if let Some(cached_programs) = session_cache_get(&self.session, key) {
                if let Some(cell) = loaded_per_pending.get_mut(pending_idx) {
                    *cell = Some(LoadedGroupState {
                        programs: cached_programs,
                        requirements: ScreenRequirements::default(),
                    });
                }
            } else {
                missing_indices.push(PendingAdmission {
                    pending_index: SlotIndex::from(pending_idx),
                    cache_key: key,
                });
            }
        }

        let ordered_missing = order_missing_by_groups(&groups, &missing_indices);
        let mut load_refusals: BTreeMap<SlotIndex, PipelineError> = BTreeMap::new();
        if !ordered_missing.is_empty() {
            let load_point = PointName::from(QueryPoint::Load);
            let load_start = self.parts.instruments.enter(load_point);
            let loaded_batch =
                self.load_missing_slots(pending, &ordered_missing, &linked_languages);
            let loaded_count = loaded_batch.len();
            for (admission, loaded) in ordered_missing.iter().zip(loaded_batch) {
                let pending_idx = usize::from(admission.pending_index);
                if let Some(slot) = pending.get(pending_idx) {
                    if let Some(first_refusal) = loaded.refused.first() {
                        self.parts
                            .instruments
                            .outcome(load_point, OutcomeName::from(QueryOutcome::Refused));
                        let err = self.map_rule_refusal(slot, first_refusal);
                        let _prev = load_refusals.insert(admission.pending_index, err);
                    } else {
                        session_cache_put(
                            &self.session,
                            admission.cache_key,
                            loaded.programs.clone(),
                        );
                        if let Some(cell) = loaded_per_pending.get_mut(pending_idx) {
                            *cell = Some(LoadedGroupState {
                                programs: loaded.programs,
                                requirements: ScreenRequirements::default(),
                            });
                        }
                    }
                }
            }
            self.parts.instruments.leave(
                load_start,
                &[MeasurementCount {
                    name: CountName::from(QueryCount::RowsOut),
                    value: CountAmount::from(u64::try_from(loaded_count).unwrap_or(u64::MAX)),
                }],
            );
        }

        LoadedPendingGroups {
            loaded: loaded_per_pending,
            refusals: load_refusals,
        }
    }

    /// Invokes `LoadPort::load` once with all missing slots in first-occurrence order.
    fn load_missing_slots(
        &self,
        pending: &[AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>],
        ordered_missing: &[PendingAdmission],
        linked_languages: &[LinkedLanguage],
    ) -> Vec<ryo_programs::LoadedRules> {
        let owned_groups = build_owned_rule_groups(pending, ordered_missing);

        let per_group_pack_rules: Vec<Vec<Vec<LoadRule<'_>>>> = owned_groups
            .iter()
            .map(|group| {
                group
                    .packs
                    .iter()
                    .map(|pack| {
                        (0_usize..pack.ids.len())
                            .filter_map(|idx| {
                                Some(LoadRule {
                                    rule: pack.ids.get(idx)?,
                                    role: RuleRole::Emits,
                                    text: pack.texts.get(idx)?,
                                    parameters: pack.params.get(idx)?.as_slice(),
                                    observes: pack.observes.get(idx)?.as_slice(),
                                    ordinal: *pack.ordinals.get(idx)?,
                                    tables: &[],
                                })
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();

        let per_group_packs: Vec<Vec<LoadPack<'_>>> = owned_groups
            .iter()
            .zip(per_group_pack_rules.iter())
            .map(|(group, rules_by_pack)| {
                group
                    .packs
                    .iter()
                    .zip(rules_by_pack.iter())
                    .map(|(pack, rules)| LoadPack {
                        modules: &pack.modules,
                        rules: rules.as_slice(),
                    })
                    .collect()
            })
            .collect();

        let groups: Vec<LoadGroup<'_>> = owned_groups
            .iter()
            .zip(per_group_packs.iter())
            .map(|(group, packs)| LoadGroup {
                packs: packs.as_slice(),
                hosted: group.hosted,
                languages: linked_languages,
            })
            .collect();

        self.parts.load.load(LoadGroups {
            groups: groups.as_slice(),
        })
    }

    /// Maps a load-time [`ryo_programs::RefusedRule`] to its [`PipelineError`], consulting
    /// `RefusalPort` only when lowering refused past `MissingParameter` and `UnknownKind`.
    fn map_rule_refusal(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
        refused: &ryo_programs::RefusedRule,
    ) -> PipelineError {
        let idx = usize::try_from(u32::from(refused.rule)).unwrap_or(usize::MAX);
        let Some(spec) = slot.specs.get(idx) else {
            return PipelineError::Execution {
                reason: Message::from(refused.refusal.to_string()),
            };
        };
        match classify_rule_refusal(&refused.refusal) {
            RefusalDisposition::MissingParameter => PipelineError::MissingParameter {
                id: spec.id.clone(),
            },
            RefusalDisposition::UnknownKind { reason } => PipelineError::Unrunnable {
                id: spec.id.clone(),
                reason: Message::from(String::from(reason)),
            },
            RefusalDisposition::ConsultRefusalPort { fallback } => {
                match self.parts.refusal.refusal(&spec.query, &slot.hosted) {
                    Refusal::Spanned(error) => PipelineError::Rule {
                        id: spec.id.clone(),
                        error,
                    },
                    Refusal::Unspanned => PipelineError::Unrunnable {
                        id: spec.id.clone(),
                        reason: Message::from(String::from(fallback)),
                    },
                }
            }
        }
    }

    /// Executes steps 4 through 7 for one admitted slot with resident `Programs`.
    fn execute_single_slot(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
        loaded: &LoadedGroupState,
        connections: &[LanguageConnection],
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
    ) -> Result<QueryReport, PipelineError> {
        let rule_count = slot.specs.len();
        let file_count = slot.files.len();
        counters.programs = Count::from(usize::from(counters.programs).saturating_add(1_usize));
        counters.bindings = Count::from(usize::from(counters.bindings).saturating_add(rule_count));
        counters.sources = Count::from(usize::from(counters.sources).saturating_add(file_count));

        let sorted_paths: Vec<FilePath> = slot.files.iter().map(|file| file.path.clone()).collect();
        let selected_per_rule = self.select_rule_files(slot, &sorted_paths);
        let plan = build_slot_plan(slot, &loaded.programs);
        let routed = self.route_slot_shards(slot, &selected_per_rule);

        let overlay_path_set: BTreeSet<FilePath> = slot.listed.overlays.keys().cloned().collect();
        let overlay_project = OverlayProject {
            overlay_paths: &overlay_path_set,
            given_inventory: &slot.listed.request.given_project_inventory,
            corpus: &self.parts.corpus,
            search_scope: &slot.listed.request.project_search_scope,
            disk_access: slot.listed.disk_access,
        };
        let physical_project = PhysicalProject {
            corpus: &self.parts.corpus,
            search_scope: &slot.listed.request.project_search_scope,
        };
        let project_authority = resolve_project_authority(&slot.listed);
        let root_check = self.resolve_root_check(&slot.listed);

        let population = self.parts.cross_file.project_population(
            &loaded.programs,
            plan.rule_ordinals.as_slice(),
            ProjectInputs {
                root: &slot.listed.root,
                authority: project_authority,
                root_check: root_check.clone(),
                inventory: sorted_paths.as_slice(),
                observe: &physical_project,
                scope: &slot.listed.request.project_search_scope,
                given_inventory: &slot.listed.request.given_project_inventory,
            },
        );
        let project_tables = [population];

        let scan_ctx = ScanRunContext {
            slot,
            loaded,
            plan: &plan,
            connections,
            prepared_languages,
            enabled_per_file: &routed.enabled_per_file,
            overlay_project: &overlay_project,
            project_tables: &project_tables,
        };
        let shard_outputs = self.run_scan_shards(&scan_ctx, routed.shards, counters)?;

        let closed_answers_list = if plan.closed_rules.is_empty() {
            Vec::new()
        } else {
            let cf_ctx = CrossFileContext {
                slot,
                programs: &loaded.programs,
                plan: &plan,
                sorted_paths: &sorted_paths,
                physical_project: &physical_project,
                project_authority,
                root_check,
            };
            self.run_cross_file_phase(cf_ctx, shard_outputs.handovers)?
        };

        self.decode_slot_report(
            slot,
            &loaded.programs,
            &shard_outputs.file_outcomes,
            &closed_answers_list,
        )
    }

    /// Evaluates compiled request and rule globs to determine which file indices each rule sees.
    fn select_rule_files(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
        sorted_paths: &[FilePath],
    ) -> Vec<SelectedRuleFiles> {
        let mut selected_per_rule = Vec::with_capacity(slot.specs.len());
        let mut tmp_selected: Vec<GlobPathOrdinal> = Vec::new();
        for rule_glob in &slot.rule_globs {
            let includes = [&slot.request_globs, &rule_glob.include];
            self.parts.path_globs.select(
                sorted_paths,
                &includes,
                &rule_glob.exclude,
                &mut tmp_selected,
            );
            let mut files: BTreeSet<FileIndex> = BTreeSet::new();
            for num in &tmp_selected {
                if let Ok(idx) = usize::try_from(u32::from(*num)) {
                    let _inserted = files.insert(FileIndex::from(idx));
                }
            }
            selected_per_rule.push(SelectedRuleFiles { files });
        }
        selected_per_rule
    }

    /// Computes per-file enabled rules and packs files into deterministic weighted worker shards.
    fn route_slot_shards(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
        selected_per_rule: &[SelectedRuleFiles],
    ) -> RoutedShards {
        let route_point = PointName::from(QueryPoint::Route);
        let route_start = self.parts.instruments.enter(route_point);
        let file_count = slot.files.len();
        let mut route_files = Vec::with_capacity(file_count);
        let mut enabled_per_file: Vec<Vec<EnabledRule>> = Vec::with_capacity(file_count);

        for (file_idx, file) in slot.files.iter().enumerate() {
            let file_key = FileIndex::from(file_idx);
            let mut enabled = Vec::new();
            for (rule_idx, selected) in selected_per_rule.iter().enumerate() {
                if selected.files.contains(&file_key) {
                    let gate = match slot.specs.get(rule_idx).map(|spec| spec.applicability) {
                        Some(QueryApplicability::AcceptedSyntax) => SyntaxGate::AcceptedOnly,
                        Some(QueryApplicability::Always) | None => SyntaxGate::AnySyntax,
                    };
                    enabled.push(EnabledRule {
                        binding: BindingPlace(Count::from(rule_idx)),
                        syntax: gate,
                        rows: RowKeeping::OnePerKey,
                        request: RequestPlace::from(0_u32),
                    });
                }
            }
            let length = file
                .bytes
                .as_ref()
                .map_or(0_u64, |buf| u64::try_from(buf.0.len()).unwrap_or(u64::MAX));
            route_files.push(RouteFile {
                index: file_key,
                length: ByteLength::from(length),
                distinct_bindings: BindingCount::from(enabled.len()),
            });
            enabled_per_file.push(enabled);
        }

        let shards = pack_shards(&route_files, ShardBudget::from(MAX_SCAN_SHARDS));
        self.parts.instruments.leave(
            route_start,
            &[
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsIn),
                    value: CountAmount::from(u64::try_from(file_count).unwrap_or(u64::MAX)),
                },
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsOut),
                    value: CountAmount::from(u64::try_from(shards.len()).unwrap_or(u64::MAX)),
                },
            ],
        );
        RoutedShards {
            enabled_per_file,
            shards,
        }
    }

    /// Resolves the [`ProjectRoot`] check state for disk versus in-memory requests.
    fn resolve_root_check(&self, listed: &ListedSlot) -> ProjectRoot {
        if listed.disk_access == DiskAccess::GivenOnly {
            return ProjectRoot::Usable;
        }
        match self.parts.corpus.root() {
            RootState::Usable => ProjectRoot::Usable,
            RootState::NotADirectory => {
                ProjectRoot::Refused(ToolMessage::from(ROOT_NOT_DIR_MESSAGE.to_owned()))
            }
            RootState::Unavailable(reason) => {
                ProjectRoot::Refused(ToolMessage::from(String::from(reason)))
            }
        }
    }

    /// Shares immutable scan inputs, fans shards across `SchedulerPort::spread`, and collects
    /// ordered file outcomes and worker handovers.
    fn run_scan_shards(
        &self,
        ctx: &ScanRunContext<'_, E>,
        shards: Vec<Shard>,
        counters: &mut BatchCounters,
    ) -> Result<ScanShardOutputs<<E::CrossFile as CrossFile>::Store>, PipelineError> {
        let screen_langs = build_screen_languages(ctx.connections, ctx.prepared_languages);
        let scan_languages: Vec<ScanLanguage<'_>> = ctx
            .connections
            .iter()
            .zip(ctx.prepared_languages.iter())
            .zip(screen_langs.iter())
            .map(|((conn, prep), screen)| ScanLanguage {
                connection: conn,
                linked: &prep.linked,
                screen,
            })
            .collect();
        let targets = build_scan_targets(Count::from(ctx.connections.len()), &ctx.plan.all_places);
        let source_paths: Vec<SourcePath<'_>> = ctx
            .slot
            .files
            .iter()
            .map(|file| SourcePath::from(file.path.as_ref()))
            .collect();
        let loads = [ScanLoad {
            programs: &ctx.loaded.programs,
            requirements: &ctx.loaded.requirements,
        }];
        let shared = self.parts.scan.share(ScanInputs {
            loads: &loads,
            bindings: ctx.plan.scan_bindings.as_slice(),
            languages: scan_languages.as_slice(),
            targets: targets.as_slice(),
            paths: source_paths.as_slice(),
            hosted: &ctx.plan.hosts,
        });

        let active_workers = shards.len().max(1_usize);
        let worker_share = WorkerShare(Count::from(active_workers));
        let transfer_vocab: Vec<TransferVocabulary<'_>> = ctx
            .connections
            .iter()
            .enumerate()
            .map(|(idx, conn)| TransferVocabulary {
                language: LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                reasons: conn.walk().unknown_reasons(),
            })
            .collect();

        let spread_result = self
            .parts
            .scheduler
            .spread(shards, |_job_num, shard| {
                self.execute_one_shard(ctx, &shared, worker_share, &transfer_vocab, shard)
            })
            .map_err(|err| PipelineError::Execution {
                reason: Message::from(err.to_string()),
            })?;

        let mut all_file_outcomes = Vec::new();
        let mut handovers = Vec::with_capacity(spread_result.values.len());
        for worker_res in spread_result.values {
            counters.merge_scan(worker_res.counters);
            all_file_outcomes.extend(worker_res.file_outcomes);
            handovers.push(worker_res.handover);
        }
        all_file_outcomes.sort_by_key(|entry| entry.file_index);
        Ok(ScanShardOutputs {
            file_outcomes: all_file_outcomes,
            handovers,
        })
    }

    /// Executes one worker shard: opens per-worker scratch, scans assigned files, closes scratch,
    /// and seals handover via `CrossFile::receive`.
    fn execute_one_shard(
        &self,
        ctx: &ScanRunContext<'_, E>,
        shared: &<E::Scan as ScanWorkers>::Shared<'_>,
        worker_share: WorkerShare,
        transfer_vocab: &[TransferVocabulary<'_>],
        batch_shard: Shard,
    ) -> ShardWorkerResult<<E::CrossFile as CrossFile>::Store> {
        let job_point = PointName::from(QueryPoint::Job);
        let job_start = self.parts.instruments.enter(job_point);
        let mut scratch = self.parts.scan.open(
            shared,
            worker_share,
            JobRules(ctx.plan.all_places.as_slice()),
        );
        let mut handover: Handover<<E::CrossFile as CrossFile>::Store> = Handover::new(
            program_symbols(&ctx.loaded.programs),
            AbsentWord::Known(absent_word(&ctx.loaded.programs)),
            transfer_vocab,
        );
        let mut job_counters = ScanCounters::default();
        let mut per_file_outcomes: Vec<FileOutcomes<<E::CrossFile as CrossFile>::Store>> =
            Vec::with_capacity(batch_shard.files.len());
        let mut file_answers = FileAnswers::default();

        for file_index in batch_shard.files {
            let file_idx = usize::from(file_index);
            let Some(held) = ctx.slot.files.get(file_idx) else {
                continue;
            };
            let source_path = SourcePath::from(held.path.as_ref());
            let file_lang =
                file_language_for(source_path, ctx.slot.source_language, ctx.connections);
            let enabled = ctx
                .enabled_per_file
                .get(file_idx)
                .map_or(&[][..], Vec::as_slice);
            let project_notes = if ctx.plan.closed_rules.is_empty() {
                ProjectNotes::Unwanted
            } else {
                let role = match self.parts.language.reads_manifest(&held.path) {
                    ManifestReading::Read => ManifestRole::Manifest,
                    ManifestReading::NotRead => ManifestRole::NotManifest,
                };
                ProjectNotes::Wanted { manifest: role }
            };
            let scan_file = ScanFile {
                file: FileId::from(u32::try_from(file_idx).unwrap_or(u32::MAX)),
                path: source_path,
                language: file_lang,
                read: held_file_read(held),
                rules: EnabledRules {
                    selection: Selection::Individual,
                    rules: enabled,
                },
                naming: match ctx.slot.listed.request.source_language {
                    SourceLanguage::Recognized => LanguageNaming::Detected,
                    SourceLanguage::Named(_) => LanguageNaming::Named,
                },
                observe: ctx.overlay_project,
                project_tables: ctx.project_tables,
                project: project_notes,
                executable: Ok(held.executable),
                root: &ctx.slot.listed.root,
            };

            file_answers.clear();
            let mut file_handover = handover.file();
            let scan_res = self.parts.scan.scan(
                scan_file,
                &mut scratch,
                &mut file_answers,
                &mut file_handover,
            );
            drop(file_handover);
            accumulate_scan_counters(&mut job_counters, scan_res.counters);
            let taken = core::mem::take(&mut file_answers.rules);
            per_file_outcomes.push(FileOutcomes {
                file_index,
                outcomes: taken,
            });
        }

        scratch.close();
        self.parts.cross_file.receive(&mut handover);
        self.parts.instruments.leave(
            job_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsIn),
                value: CountAmount::from(
                    u64::try_from(per_file_outcomes.len()).unwrap_or(u64::MAX),
                ),
            }],
        );
        ShardWorkerResult {
            file_outcomes: per_file_outcomes,
            handover,
            counters: job_counters,
        }
    }

    /// Evaluates cross-file rules across all worker handovers.
    fn run_cross_file_phase(
        &self,
        ctx: CrossFileContext<'_, E>,
        handovers: Vec<Handover<<E::CrossFile as CrossFile>::Store>>,
    ) -> Result<Vec<ryo_engine::CrossFileAnswer<<E::CrossFile as CrossFile>::Store>>, PipelineError>
    {
        let cf_point = PointName::from(QueryPoint::CrossFile);
        let cf_start = self.parts.instruments.enter(cf_point);
        let req_files = build_request_files(&ctx.slot.files);
        let cf_request = CrossFileRequest {
            inputs: ProjectInputs {
                root: &ctx.slot.listed.root,
                authority: ctx.project_authority,
                root_check: ctx.root_check,
                inventory: ctx.sorted_paths,
                observe: ctx.physical_project,
                scope: &ctx.slot.listed.request.project_search_scope,
                given_inventory: &ctx.slot.listed.request.given_project_inventory,
            },
            rules: ctx.plan.closed_rules.as_slice(),
            programs: ctx.programs,
            request: RequestPlace::from(0_u32),
            inventory_files: req_files.as_slice(),
            files: req_files.as_slice(),
            hosted: &ctx.plan.hosts,
        };
        let cf_requests = [cf_request];
        let mut retained_populations = ClosedPopulations::new();
        let cf_run = CrossFileRun {
            requests: &cf_requests,
            bindings: ctx.plan.scan_bindings.as_slice(),
            registered_work: Count::from(ctx.plan.closed_rules.len()),
        };
        let cf_res = self.parts.cross_file.cross_file(
            cf_run,
            Handovers(handovers),
            &mut retained_populations,
        );
        self.parts.instruments.leave(cf_start, &[]);

        match cf_res {
            Ok(cf_answers) => Ok(cf_answers.rules),
            Err(CrossFileError::MemoryRead(message)) => Err(PipelineError::Io {
                what: super::types::Port::Corpus,
                reason: ReadFailure::from(String::from(message)),
            }),
            Err(CrossFileError::WorkersFailed) => Err(PipelineError::Execution {
                reason: Message::from(CROSS_FILE_FAILED_MESSAGE),
            }),
        }
    }

    /// Decodes per-file and cross-file engine answers into a finished [`QueryReport`].
    fn decode_slot_report(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
        programs: &Programs,
        all_file_outcomes: &[FileOutcomes<<E::CrossFile as CrossFile>::Store>],
        closed_answers_list: &[ryo_engine::CrossFileAnswer<<E::CrossFile as CrossFile>::Store>],
    ) -> Result<QueryReport, PipelineError> {
        let decode_point = PointName::from(QueryPoint::Decode);
        let decode_start = self.parts.instruments.enter(decode_point);
        let mut report = QueryReport::default();

        for held in &slot.files {
            if let Some(failure) = &held.failure {
                report.unread.push(Unread {
                    path: held.path.clone(),
                    reason: ReadFailure::from(failure.reason.clone()),
                });
            }
        }

        for file_entry in all_file_outcomes {
            let file_path = slot
                .files
                .get(usize::from(file_entry.file_index))
                .map_or_else(FilePath::default, |held| held.path.clone());
            for outcome in &file_entry.outcomes {
                let rule_idx = usize::from(outcome.binding.0);
                let Some(spec) = slot.specs.get(rule_idx) else {
                    continue;
                };
                let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));
                let emit = program_emit(programs, ordinal);
                let plan = program_plan(programs, ordinal);
                let emit_node =
                    PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(u32::MAX));
                let shape = ryo_operators::prepare::service::shape(plan, emit_node);
                let decoded = match &outcome.answer {
                    RuleAnswer::Empty { partial } => {
                        decode_empty_answer(&spec.id, &file_path, partial)
                    }
                    RuleAnswer::Rows {
                        rows,
                        words,
                        partial,
                    } => {
                        decode_rows_answer(&spec.id, &file_path, emit, shape, rows, words, partial)
                    }
                    RuleAnswer::SyntaxRejected => decode_syntax_rejected(&spec.id, &file_path),
                    RuleAnswer::Refused(refusal) => {
                        self.parts.instruments.leave(decode_start, &[]);
                        return Err(PipelineError::Execution {
                            reason: Message::from(refusal.to_string()),
                        });
                    }
                };
                report.rows.extend(decoded.rows);
                report.skipped.extend(decoded.skipped);
                report.unknowns.extend(decoded.unknowns);
            }
        }

        for closed in closed_answers_list {
            let rule_idx = usize::try_from(u32::from(closed.rule)).unwrap_or(usize::MAX);
            let Some(spec) = slot.specs.get(rule_idx) else {
                continue;
            };
            let emit = program_emit(programs, closed.rule);
            let plan = program_plan(programs, closed.rule);
            let emit_node =
                PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(u32::MAX));
            let shape = ryo_operators::prepare::service::shape(plan, emit_node);
            let repo_path = FilePath::default();
            let mut decoded = match &closed.answer {
                RuleAnswer::Empty { partial } => decode_empty_answer(&spec.id, &repo_path, partial),
                RuleAnswer::Rows {
                    rows,
                    words,
                    partial,
                } => decode_rows_answer(&spec.id, &repo_path, emit, shape, rows, words, partial),
                RuleAnswer::SyntaxRejected => decode_syntax_rejected(&spec.id, &repo_path),
                RuleAnswer::Refused(refusal) => {
                    self.parts.instruments.leave(decode_start, &[]);
                    return Err(PipelineError::Execution {
                        reason: Message::from(refusal.to_string()),
                    });
                }
            };
            append_cross_file_extras(&spec.id, &closed.skipped, &closed.partial, &mut decoded);
            report.rows.extend(decoded.rows);
            report.skipped.extend(decoded.skipped);
            report.unknowns.extend(decoded.unknowns);
        }

        self.parts.instruments.leave(
            decode_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(report.rows.len()).unwrap_or(u64::MAX)),
            }],
        );
        Ok(report)
    }
}

/// Accumulated batch counters merged into [`RoundTally`].
#[derive(Default)]
struct BatchCounters {
    /// Distinct programs count.
    programs: Count,
    /// Distinct bindings count.
    bindings: Count,
    /// Distinct sources count.
    sources: Count,
    /// Physical reads count.
    reads: Count,
    /// Lent files count.
    files: Count,
    /// Skipped rule evaluations.
    skipped: Count,
    /// Evaluated rules.
    evaluated: Count,
    /// Productive rules.
    productive: Count,
    /// Refused files.
    refused_files: Count,
    /// Certified pairs.
    certified: Count,
    /// Empty evaluations.
    empty: Count,
    /// Literal positions.
    literal_positions: Count,
    /// Distinct pairs.
    distinct_pairs: Count,
    /// Visit projects.
    visit_projects: Count,
    /// Step runs.
    step_runs: Count,
    /// Nodes made.
    nodes_made: Count,
}

impl BatchCounters {
    /// Merges one shard's [`ScanCounters`] into batch totals.
    fn merge_scan(&mut self, scan: ScanCounters) {
        self.files =
            Count::from(usize::from(self.files).saturating_add(usize::from(scan.files_lent)));
        self.skipped = Count::from(
            usize::from(self.skipped)
                .saturating_add(usize::try_from(u64::from(scan.skipped)).unwrap_or(usize::MAX)),
        );
        self.evaluated = Count::from(
            usize::from(self.evaluated)
                .saturating_add(usize::try_from(u64::from(scan.evaluated)).unwrap_or(usize::MAX)),
        );
        self.productive = Count::from(
            usize::from(self.productive)
                .saturating_add(usize::try_from(u64::from(scan.productive)).unwrap_or(usize::MAX)),
        );
        self.refused_files = Count::from(
            usize::from(self.refused_files)
                .saturating_add(usize::try_from(u64::from(scan.refused)).unwrap_or(usize::MAX)),
        );
        self.certified = Count::from(
            usize::from(self.certified)
                .saturating_add(usize::try_from(u64::from(scan.certified)).unwrap_or(usize::MAX)),
        );
        self.empty = Count::from(
            usize::from(self.empty)
                .saturating_add(usize::try_from(u64::from(scan.empty)).unwrap_or(usize::MAX)),
        );
        self.literal_positions = Count::from(
            usize::from(self.literal_positions).saturating_add(usize::from(scan.literal_positions)),
        );
        self.distinct_pairs = Count::from(
            usize::from(self.distinct_pairs).saturating_add(usize::from(scan.distinct_pairs)),
        );
        self.visit_projects = Count::from(
            usize::from(self.visit_projects).saturating_add(usize::from(scan.visit_projects)),
        );
        self.step_runs = Count::from(
            usize::from(self.step_runs)
                .saturating_add(usize::try_from(u64::from(scan.step_runs)).unwrap_or(usize::MAX)),
        );
        self.nodes_made = Count::from(
            usize::from(self.nodes_made)
                .saturating_add(usize::try_from(u64::from(scan.nodes_made)).unwrap_or(usize::MAX)),
        );
    }
}

/// Accumulates one file's [`ScanCounters`] into a shard total.
fn accumulate_scan_counters(total: &mut ScanCounters, delta: ScanCounters) {
    total.files_lent =
        Count::from(usize::from(total.files_lent).saturating_add(usize::from(delta.files_lent)));
    total.skipped = (u64::from(total.skipped).saturating_add(u64::from(delta.skipped))).into();
    total.certified =
        (u64::from(total.certified).saturating_add(u64::from(delta.certified))).into();
    total.evaluated =
        (u64::from(total.evaluated).saturating_add(u64::from(delta.evaluated))).into();
    total.productive =
        (u64::from(total.productive).saturating_add(u64::from(delta.productive))).into();
    total.empty = (u64::from(total.empty).saturating_add(u64::from(delta.empty))).into();
    total.refused = (u64::from(total.refused).saturating_add(u64::from(delta.refused))).into();
    total.step_runs =
        (u64::from(total.step_runs).saturating_add(u64::from(delta.step_runs))).into();
    total.nodes_made =
        (u64::from(total.nodes_made).saturating_add(u64::from(delta.nodes_made))).into();
    total.distinct_pairs = Count::from(
        usize::from(total.distinct_pairs).saturating_add(usize::from(delta.distinct_pairs)),
    );
    total.literal_positions = Count::from(
        usize::from(total.literal_positions).saturating_add(usize::from(delta.literal_positions)),
    );
    total.visit_projects = Count::from(
        usize::from(total.visit_projects).saturating_add(usize::from(delta.visit_projects)),
    );
}

/// Transfers accumulated [`BatchCounters`] into a [`RoundTally`].
fn apply_round_counters(tally: &mut RoundTally, counters: &BatchCounters) {
    tally.programs = counters.programs;
    tally.bindings = counters.bindings;
    tally.sources = counters.sources;
    tally.reads = counters.reads;
    tally.files = counters.files;
    tally.skipped = counters.skipped;
    tally.evaluated = counters.evaluated;
    tally.productive = counters.productive;
    tally.refused_files = counters.refused_files;
    tally.certified = counters.certified;
    tally.empty = counters.empty;
    tally.literal_positions = counters.literal_positions;
    tally.distinct_pairs = counters.distinct_pairs;
    tally.visit_projects = counters.visit_projects;
    tally.step_runs = counters.step_runs;
    tally.nodes_made = counters.nodes_made;
}

/// Extracts base paths, walk unreadables, and stamped entries from a [`CorpusInventory`].
fn extract_inventory(inventory: CorpusInventory) -> ExtractedInventory {
    match inventory {
        CorpusInventory::Listed { paths, overlay } => {
            let mut out_paths: Vec<FilePath> = paths.as_ref().to_vec();
            let mut unread = Vec::new();
            let mut entries = BTreeMap::new();
            for item in overlay {
                collect_corpus_input(item, &mut out_paths, &mut unread, &mut entries);
            }
            ExtractedInventory {
                paths: out_paths,
                unread,
                entries,
            }
        }
        CorpusInventory::Walked(items) => {
            let mut out_paths = Vec::with_capacity(items.len());
            let mut unread = Vec::new();
            let mut entries = BTreeMap::new();
            for item in items {
                collect_corpus_input(item, &mut out_paths, &mut unread, &mut entries);
            }
            ExtractedInventory {
                paths: out_paths,
                unread,
                entries,
            }
        }
    }
}

/// Appends one [`CorpusInput`] into path list, unread list, and stamped-entry index.
fn collect_corpus_input(
    input: CorpusInput,
    out_paths: &mut Vec<FilePath>,
    unread: &mut Vec<Unread>,
    entries: &mut BTreeMap<FilePath, OwnedCorpusEntry>,
) {
    match input {
        CorpusInput::Available(entry) => {
            let path = match &entry {
                OwnedCorpusEntry::Listed(path) => path.clone(),
                OwnedCorpusEntry::Stamped(stamped) => stamped.path.clone(),
            };
            if !out_paths.contains(&path) {
                out_paths.push(path.clone());
            }
            let _prev = entries.insert(path, entry);
        }
        CorpusInput::ReadFailed { entry, reason } => {
            let path = match entry {
                OwnedCorpusEntry::Listed(path) => path,
                OwnedCorpusEntry::Stamped(stamped) => stamped.path,
            };
            unread.push(Unread { path, reason });
        }
        CorpusInput::Unreadable { path, reason } => {
            unread.push(Unread { path, reason });
        }
    }
}

/// Merges walk unreadables into a completed report without duplicating existing entries.
fn merge_walk_unread(report: &mut QueryReport, walk_unread: &[Unread]) {
    for entry in walk_unread {
        if !report.unread.contains(entry) {
            report.unread.push(entry.clone());
        }
    }
}

/// Encodes one completed report into a [`KeptEntry`] queued for `CachePort::keep`.
fn push_kept_entry<G>(slot: &AdmittedSlot<G>, report: &QueryReport, entries: &mut Vec<KeptEntry>) {
    let payload = report_to_payload(report);
    let whole = KeptRecord::from(encode_payload(&payload).0);
    let mut files = BTreeMap::new();
    for held in &slot.files {
        let file_key = KeptKey::from(
            derive_file_key(&FileKeySeed {
                path: held.path.clone(),
                mode: held.mode_bits,
                executable: held.executable_tag,
                content: held.content,
            })
            .0,
        );
        let _prev = files.insert(file_key, KeptRecord::default());
    }
    entries.push(KeptEntry {
        key: slot.scope_key,
        scope: KeptScope { whole, files },
    });
}

/// Owned rule-pack columns built before borrowing into [`LoadGroups`].
struct OwnedRulePack {
    /// Shared module catalog for all rules in this pack.
    modules: QueryModuleCatalog,
    /// Ordered rule identifiers.
    ids: Vec<RuleId>,
    /// Ordered rule source texts.
    texts: Vec<RuleText>,
    /// Ordered parameter bindings per rule.
    params: Vec<Vec<Parameter>>,
    /// Ordered observation bindings per rule.
    observes: Vec<Vec<ContextObservation>>,
    /// Ordered rule ordinals.
    ordinals: Vec<RuleOrdinal>,
}

/// Prepared per-slot engine bindings, host table wrapper, and cross-file schedule.
struct SlotExecutionPlan {
    /// Single-element host table array for engine calls.
    hosts: [RequestHosts; 1],
    /// Scan bindings in ordinal order.
    scan_bindings: Vec<ScanBinding>,
    /// All binding places in ordinal order.
    all_places: Vec<BindingPlace>,
    /// Rules requiring cross-file evaluation.
    closed_rules: Vec<ClosedRule>,
    /// Rule ordinals in slot order.
    rule_ordinals: Vec<RuleOrdinal>,
}

/// Borrowed inputs passed into parallel scan shard execution.
struct ScanRunContext<'a, E>
where
    E: PipelineEnv + 'a,
{
    /// Admitted slot under execution.
    slot: &'a AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
    /// Loaded programs and screen requirements.
    loaded: &'a LoadedGroupState,
    /// Prepared host tables and bindings.
    plan: &'a SlotExecutionPlan,
    /// Linked language connections.
    connections: &'a [LanguageConnection],
    /// Prepared language metadata.
    prepared_languages: &'a [PreparedLanguage],
    /// Enabled rules per file ordinal.
    enabled_per_file: &'a [Vec<EnabledRule>],
    /// Overlay-aware project file reader.
    overlay_project: &'a OverlayProject<'a, E::Corpus>,
    /// Single-element project population table slice.
    project_tables: &'a [<E::Scan as ScanWorkers>::Project],
}

/// Inputs passed into the cross-file evaluation phase.
struct CrossFileContext<'a, E>
where
    E: PipelineEnv,
{
    /// Admitted slot under execution.
    slot: &'a AdmittedSlot<<E::PathGlobs as PathGlobsPort>::Compiled>,
    /// Loaded programs for this slot.
    programs: &'a Programs,
    /// Prepared bindings and host tables.
    plan: &'a SlotExecutionPlan,
    /// Sorted effective file paths.
    sorted_paths: &'a [FilePath],
    /// Physical project file reader.
    physical_project: &'a PhysicalProject<'a, E::Corpus>,
    /// Project repository authority.
    project_authority: ProjectAuthority<'a>,
    /// Root check status.
    root_check: ProjectRoot,
}

/// Resolves missing slots, records refusal counts and reasons into `tally`, and returns ordered
/// final results together with the count of successful reports.
fn finalize_batch_results(
    results: Vec<Option<Result<QueryReport, PipelineError>>>,
    tally: &mut RoundTally,
) -> FinalizedBatch {
    let mut final_results = Vec::with_capacity(results.len());
    let mut refused_count = 0_usize;
    let mut ok_reports = 0_usize;
    for entry in results {
        let resolved = entry.unwrap_or_else(|| {
            Err(PipelineError::Execution {
                reason: Message::from(MISSING_RESULT_MESSAGE),
            })
        });
        match &resolved {
            Ok(_) => ok_reports = ok_reports.saturating_add(1_usize),
            Err(err) => {
                refused_count = refused_count.saturating_add(1_usize);
                let key = SessionFailureReason::from(err.to_string());
                let prev = tally.reasons.get(&key).copied().unwrap_or_default();
                let _old = tally
                    .reasons
                    .insert(key, Count::from(usize::from(prev).saturating_add(1_usize)));
            }
        }
        final_results.push(resolved);
    }
    tally.refused = Count::from(refused_count);
    FinalizedBatch {
        results: final_results,
        ok_reports: Count::from(ok_reports),
    }
}

/// Extracts [`AdmittedRuleSpec`] entries from a [`CorpusQueryRequest`] in rule-map order.
fn build_admitted_specs(request: &CorpusQueryRequest) -> Vec<AdmittedRuleSpec> {
    request
        .rules
        .iter()
        .map(|(id, named)| AdmittedRuleSpec {
            id: id.clone(),
            query: named.query.clone(),
            applicability: named.applicability,
            parameters: named.parameters.clone(),
            observations: named.observations.clone(),
            include_patterns: named
                .include
                .iter()
                .map(|glob| PatternSpelling::from(glob.as_ref()))
                .collect(),
            exclude_patterns: named
                .exclude
                .iter()
                .map(|glob| PatternSpelling::from(glob.as_ref()))
                .collect(),
        })
        .collect()
}

/// Derives the deterministic [`KeptKey`] for one admitted slot.
fn compute_scope_key(
    listed: &ListedSlot,
    specs: &[AdmittedRuleSpec],
    prepared_languages: &[PreparedLanguage],
    mut file_seeds: Vec<FileKeySeed>,
) -> KeptKey {
    file_seeds.sort_by(|left, right| left.path.cmp(&right.path));
    let scope_seed = ScopeKeySeed {
        languages: prepared_languages
            .iter()
            .map(|lang| ScopeLanguageSeed {
                name: lang.name.clone(),
                build: lang.build.clone(),
                configuration: lang.config.clone(),
            })
            .collect(),
        source_language: match &listed.request.source_language {
            SourceLanguage::Recognized => SeedText::from(RECOGNIZED_LANGUAGE_SEED),
            SourceLanguage::Named(name) => SeedText::from(name.as_ref()),
        },
        root: SeedText::from(listed.root.as_ref()),
        rules: specs
            .iter()
            .map(|spec| {
                let root_id: &str = query_source_id_text(query_root_id(&spec.query)).into();
                let root_text: &str = query_root(&spec.query).into();
                ScopeRuleSeed {
                    id: SeedText::from(spec.id.to_string()),
                    root_id: SeedText::from(root_id),
                    root_text: SeedText::from(root_text),
                    module_digest: catalog_digest(query_modules(&spec.query)),
                    params_digest: rule_params_digest(spec),
                }
            })
            .collect(),
        globs: listed
            .request
            .files
            .iter()
            .map(|glob| SeedText::from(glob.as_ref()))
            .collect(),
        files: file_seeds,
    };
    KeptKey::from(derive_scope_key(&scope_seed).0)
}

/// Orders missing admission entries in compatible-group first-occurrence order.
fn order_missing_by_groups(
    groups: &[CompatibleGroup],
    missing_indices: &[PendingAdmission],
) -> Vec<PendingAdmission> {
    let mut ordered = Vec::with_capacity(missing_indices.len());
    for group in groups {
        for &pending_idx in &group.slots {
            if let Some(&entry) = missing_indices
                .iter()
                .find(|candidate| candidate.pending_index == pending_idx)
            {
                ordered.push(entry);
            }
        }
    }
    ordered
}

/// Builds owned rule-pack groups for every missing pending slot in `ordered_missing`.
fn build_owned_rule_groups<'a, G>(
    pending: &'a [AdmittedSlot<G>],
    ordered_missing: &[PendingAdmission],
) -> Vec<OwnedRuleGroup<'a>> {
    let mut owned_groups = Vec::with_capacity(ordered_missing.len());
    for admission in ordered_missing {
        let Some(slot) = pending.get(usize::from(admission.pending_index)) else {
            continue;
        };
        let mut packs: Vec<OwnedRulePack> = Vec::new();
        for (rule_idx, spec) in slot.specs.iter().enumerate() {
            let catalog = query_modules(&spec.query).clone();
            let root_text: &str = query_root(&spec.query).into();
            let rule_text = RuleText::Written(QueryText::from(root_text.to_owned()));
            let params: Vec<Parameter> = spec
                .parameters
                .iter()
                .map(|(name, value)| Parameter {
                    name: name.clone(),
                    value: parameter_value_to_constant(value),
                })
                .collect();
            let obs = slot.observations.get(rule_idx).cloned().unwrap_or_default();
            let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));

            if let Some(pack) = packs
                .iter_mut()
                .find(|existing| existing.modules == catalog)
            {
                pack.ids.push(spec.id.clone());
                pack.texts.push(rule_text);
                pack.params.push(params);
                pack.observes.push(obs);
                pack.ordinals.push(ordinal);
            } else {
                packs.push(OwnedRulePack {
                    modules: catalog,
                    ids: vec![spec.id.clone()],
                    texts: vec![rule_text],
                    params: vec![params],
                    observes: vec![obs],
                    ordinals: vec![ordinal],
                });
            }
        }
        owned_groups.push(OwnedRuleGroup {
            packs,
            hosted: slot.hosted.as_slice(),
        });
    }
    owned_groups
}

/// Builds host tables, scan bindings, and cross-file schedule for one admitted slot.
fn build_slot_plan<G>(slot: &AdmittedSlot<G>, programs: &Programs) -> SlotExecutionPlan {
    let rule_count = slot.specs.len();
    let mut path_index: BTreeMap<FilePath, FileId> = BTreeMap::new();
    for (idx, file) in slot.files.iter().enumerate() {
        let id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let _prev = path_index.insert(file.path.clone(), id);
    }
    let hosts = [build_request_hosts(
        slot.listed.request.hosted.clone(),
        path_index,
    )];

    let mut scan_bindings = Vec::with_capacity(rule_count);
    let mut all_places = Vec::with_capacity(rule_count);
    let mut closed_rules = Vec::new();
    let mut rule_ordinals = Vec::with_capacity(rule_count);

    for idx in 0_usize..rule_count {
        let ordinal = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
        rule_ordinals.push(ordinal);
        let place = BindingPlace(Count::from(idx));
        all_places.push(place);
        let hosted_refs: Box<[HostSource]> = program_hosted(programs, ordinal)
            .iter()
            .map(|&table| HostSource {
                supplier: Count::from(0_usize),
                table,
            })
            .collect();
        scan_bindings.push(ScanBinding {
            load: Count::from(0_usize),
            rule: ordinal,
            slice: BindingSlice::Ordinary,
            hosted: hosted_refs,
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        });
        let cov = program_coverage(programs, ordinal, BindingSlice::Ordinary);
        if cov.emit == StepScope::CrossFile
            || !matches!(program_cut(programs, ordinal), RuleCut::FileLocal)
        {
            closed_rules.push(ClosedRule {
                binding: place,
                rule: ordinal,
                rows: RowKeeping::OnePerKey,
            });
        }
    }

    SlotExecutionPlan {
        hosts,
        scan_bindings,
        all_places,
        closed_rules,
        rule_ordinals,
    }
}

/// Resolves [`ProjectAuthority`] from the slot's declared repository source.
fn resolve_project_authority(listed: &ListedSlot) -> ProjectAuthority<'_> {
    match &listed.request.project_inputs.repository {
        RepositorySource::Given => ProjectAuthority::Given,
        RepositorySource::Disk(dir) => ProjectAuthority::Disk(dir.as_path()),
        RepositorySource::FromCorpus => {
            if listed.disk_access == DiskAccess::Permitted {
                ProjectAuthority::Disk(listed.request.root.as_path())
            } else {
                ProjectAuthority::Given
            }
        }
    }
}

/// Builds per-language [`ScreenLanguage`] views for `Scan::share`.
fn build_screen_languages<'a>(
    connections: &'a [LanguageConnection],
    prepared_languages: &'a [PreparedLanguage],
) -> Vec<ScreenLanguage<'a>> {
    connections
        .iter()
        .zip(prepared_languages.iter())
        .enumerate()
        .map(|(idx, (conn, prep))| ScreenLanguage {
            language: LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            kinds: prep.kinds.as_slice(),
            fields: prep.fields.as_slice(),
            words: conn.walk().source_words(),
            relations: prep.offers.as_slice(),
        })
        .collect()
}

/// Builds [`ScanTarget`] entries covering unclaimed files and every linked language.
fn build_scan_targets(language_count: Count, all_places: &[BindingPlace]) -> Vec<ScanTarget<'_>> {
    let count = usize::from(language_count);
    let mut targets = Vec::with_capacity(count.saturating_add(1_usize));
    targets.push(ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: all_places,
    });
    for idx in 0_usize..count {
        targets.push(ScanTarget {
            language: FileLanguage::Claimed(LanguageNumber::from(
                u32::try_from(idx).unwrap_or(u32::MAX),
            )),
            bindings: all_places,
        });
    }
    targets
}

/// Maps one [`HeldFile`] to a [`FileRead`] view for per-file scanning.
fn held_file_read(held: &HeldFile) -> FileRead<'_> {
    match (&held.bytes, &held.failure) {
        (Some(bytes), _) => FileRead::Available {
            bytes: EngineFileBytes::from(bytes.0.as_slice()),
            executable: held.executable,
        },
        (
            None,
            Some(HeldReadFailure {
                kind: ReadFailureKind::Missing,
                reason,
            }),
        ) => FileRead::Missing(reason),
        (
            None,
            Some(HeldReadFailure {
                kind: ReadFailureKind::Unreadable,
                reason,
            }),
        ) => FileRead::Unreadable(reason),
        (None, None) => FileRead::Available {
            bytes: EngineFileBytes::from(&[][..]),
            executable: held.executable,
        },
    }
}

/// Maps slot [`HeldFile`]s into [`RequestFile`] entries for cross-file evaluation.
fn build_request_files(files: &[HeldFile]) -> Vec<RequestFile<'_>> {
    files
        .iter()
        .enumerate()
        .map(|(idx, held)| {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            match (&held.bytes, &held.failure) {
                (Some(bytes), _) => RequestFile::Read {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                    bytes: EngineFileBytes::from(bytes.0.as_slice()),
                },
                (
                    None,
                    Some(HeldReadFailure {
                        kind: ReadFailureKind::Unreadable,
                        reason,
                    }),
                ) => RequestFile::Unread {
                    file: file_id,
                    refused: ryo_language::Refused {
                        path: held.path.clone(),
                        reason: ToolMessage::from(String::from(reason.clone())),
                    },
                },
                (
                    None,
                    Some(HeldReadFailure {
                        kind: ReadFailureKind::Missing,
                        ..
                    })
                    | None,
                ) => RequestFile::Absent {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                },
            }
        })
        .collect()
}
