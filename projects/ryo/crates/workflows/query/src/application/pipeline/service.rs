// ignore: idiomatic.arch/file-length - Cohesive nine-step PipelineService<E> orchestration after extracting key_inputs, engine_plan, and batch_decode domain concepts (nu-hex closes application/pipeline, forbids collaborator parameters on free functions, forbids sibling application imports, and clippy::multiple_inherent_impl forbids splitting inherent impls).

//! Nine-step query execution pipeline (`PipelineService<E>`) owning bounded `SessionCache`,
//! disk-observation recording project bridges, and full scan/cross-file/cache orchestration.

use super::constants::{
    CHANGED_WHILE_READING_MESSAGE, CROSS_FILE_FAILED_MESSAGE, DISK_OBSERVATION_LOG,
    GIANT_FILE_BYTES, MAX_CONCURRENT_GIANT_FILES, MAX_SCAN_SHARDS, MISSING_PROGRAMS_MESSAGE,
    MISSING_RESULT_MESSAGE, MISSING_SOURCE_MESSAGE, NOT_A_FILE_MESSAGE, RECOGNIZED_LANGUAGE_SEED,
    ROOT_NOT_DIR_MESSAGE, SESSION_CACHE, STAMP_DIGEST_BUFFER_BYTES, STAMP_DIGEST_DOMAIN,
    UNCLAIMED_LANGUAGE_REASON,
};
use super::errors::PipelineError;
use super::types::{
    AdmittedGiantFile, AdmittedSlot, BatchCounters, CachedAdmission, CachedCatalogDigest,
    CachedProgramGroup, CaseSource, CompiledSlotGlobs, Corpus, CorpusQueryRequest, DigestRecording,
    DiskAccess, DiskObservationLog, ExecutedSlotOutputs, ExecutedSlotReport, ExtractedInventory,
    FinishedObservations, GiantFileGate, GiantFilePermit, GiantGateState, HeldBytes, HeldFile,
    HeldReadFailure, HeldSource, ListedSlot, LoadedGroupState, ObservationCompleteness,
    PendingAdmission, Port, PublishEligibility, QueryCount, QueryOutcome, QueryPoint, QueryReport,
    ReadFailureKind, RuleGlobs, ScanShardOutputs, SessionCache, ShardWorkerResult, StampMatch,
    UnclaimedPolicy, Unread, WorkerFileDigest, WorkerReadFailure, WorkerScanFailure,
};
use crate::domain::admit::errors::AdmitError;
use crate::domain::admit::service::{
    AdmissionGroups, assign_rule_ordinals, classify_rule_refusal, resolve_observations,
    resolve_source_language, validate_host_relations,
};
use crate::domain::admit::types::{
    AdmittedRuleSpec, CompatibleGroup, PatternSpelling, RefusalDisposition, ResolvedSourceLanguage,
    SlotHosted, SlotIndex, SourceLanguage,
};
use crate::domain::answer_codec::concepts::key_inputs::service::{
    ProjectHasher, build_scope_rules_with, catalog_digest, group_admission_key_from_rules,
    host_relation_digest,
};
use crate::domain::answer_codec::concepts::key_inputs::types::{
    ClosedInventoryKey, CorpusModeKey, ProjectKeyInputs, ProjectRepositoryKey,
};
use crate::domain::answer_codec::service::{
    ScopeHasher, decode_payload, digest_bytes, encode_payload,
};
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, EncodedPayload, EncodedSlice, ExecutableFlagTag, FileKeySeed,
    FileModeBits, ReadStateTag, ScopeKeySeed, ScopeLanguageSeed, ScopePayload, ScopeRuleSeed,
    SeedText, UnreadRecord,
};
use crate::domain::decode::concepts::batch_decode::service::SlotDecoder;
use crate::domain::decode::concepts::batch_decode::types::FileOutcomes;
use crate::domain::route::concepts::engine_plan::service::{
    RoutingPolicy, ShardPlanner, accumulate_scan_counters, build_rule_packs, build_scan_targets,
    build_screen_languages, build_slot_plan_with_keeping, file_language_for, prepare_languages,
    slice_candidate_ordinals,
};
use crate::domain::route::concepts::engine_plan::types::{
    NotesRequirement, OwnedRuleGroup, PreparedLanguage, RouteFileLength, SelectedRuleFiles,
    SlotExecutionPlan,
};
use crate::domain::route::service::OverlayMerger;
use crate::domain::route::types::{
    ByteLength, FileIndex, OverlayEntry, RequestHosts, Shard, ShardBudget,
};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    CachePersistence, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope, ScopeIndex,
};
use crate::outbound::corpus::constants::MAX_READ_FILE_BYTES;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusEntry, CorpusInput, CorpusInventory, CorpusListing, DiskMode,
    FileExecutable, FileOrigin, FileStat, FileVersion, OwnedCorpusEntry, ReadFailure,
    RepositorySource, RootState, Stamp, StampedEntry,
};
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::path_globs::types::{GlobPathOrdinal, SortedPaths};
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::JobCount;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
use core::fmt;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::{
    AbsentWord, ClosedPopulations, CrossFile, CrossFileAnswer, CrossFileError, CrossFileRequest,
    CrossFileRun, CrossFileSource, EnabledRule, EnabledRules,
    ExecutablePermission as EngineExecutable, FileAnswers, FileBytes as EngineFileBytes,
    FileLanguage, FileRead, Handover, Handovers, InputReadFailure, JobRules, ManifestRole,
    ProjectAuthority, ProjectInputs, ProjectNotes, ProjectPopulation, ProjectReach, ProjectRoot,
    ProjectSource, RequestFile, RequestPlace, RowKeeping, RuleAnswer, Scan, ScanBinding,
    ScanCounters, ScanFile, ScanInputs, ScanLanguage, ScanLoad, ScanWorkers, ScreenRequirements,
    SelectionNumber, TransferVocabulary, WorkerState as _,
};
use ryo_language::{
    Bytes, Coverage, EntryObservation, FilePath, FileProject, GivenProjectInventory,
    LanguageConnection, LanguageNaming, LanguageNumber, LanguagePort, ManifestReading,
    ObservedEntries, ObservedEntryState, PrimaryFileRole, ProjectInventoryCompleteness,
    ProjectSearchScope, RootPath, SourcePath, ToolMessage,
};
use ryo_operators::RuleOrdinal;
use ryo_plan::lower::types::RuleRole;
use ryo_programs::{
    LinkedLanguage, Programs, absent_word, bases as program_bases, symbols as program_symbols,
};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::interface::Catalog as _,
    catalog::types::{NameRef, Provenance, Relation, RelationLookup, RelationNotes, RowScope},
    cells::types::FileId,
    description::interface::Description as _,
};
use ryo_ryoql::QueryModuleCatalog;
use ryo_ryoql::syntax::service::identity as catalog_identity;
use ryo_table::{Count, PackTables, WorkerShare};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Output of [`PipelineService::execute_checked`] carrying both per-slot results and the
/// pre-publish gate check outcome.
pub(crate) struct CheckedBatchResult<E2> {
    /// Completed reports or errors in original request order.
    pub(crate) results: Vec<Result<QueryReport, PipelineError>>,
    /// Result of the pre-publish gate closure (e.g. post-run memory budget check).
    pub(crate) publish_gate: Result<(), E2>,
}

/// Pair of request slot index and its computed query answer or error.
struct SlotAnswer {
    /// Original request slot index.
    slot: ScopeIndex,
    /// Completed report or pipeline error.
    answer: Result<QueryReport, PipelineError>,
}

/// Output of steps 2 through 8 returned from `SchedulerOutboundPort::on_owner`.
struct RunnableBatchOutput<E2> {
    /// Answers for every runnable slot.
    answers: Vec<SlotAnswer>,
    /// Aggregated scan and admission counters.
    counters: BatchCounters,
    /// Outcome of the optional pre-publish gate check.
    publish_gate: Result<(), E2>,
}

/// Result of resolving cached admissions and loading missing rule groups.
struct LoadedPendingGroups {
    /// Resident programs per pending slot index.
    loaded: Vec<Option<LoadedGroupState>>,
    /// Load-time refusals keyed by pending slot index.
    refusals: BTreeMap<SlotIndex, PipelineError>,
}

/// Final ordered results and successful report count produced by step 9.
struct FinalizedBatch {
    /// Results in original request order.
    results: Vec<Result<QueryReport, PipelineError>>,
    /// Count of successful reports.
    ok_reports: Count,
}

/// Maps prepared language metadata into [`ScopeLanguageSeed`] values for key derivation.
fn language_seeds_from(prepared: &[PreparedLanguage]) -> Vec<ScopeLanguageSeed> {
    prepared
        .iter()
        .map(|lang| ScopeLanguageSeed {
            name: SeedText::from(lang.name.as_ref()),
            build: SeedText::from(lang.build.as_ref()),
            configuration: SeedText::from(lang.config.0.as_ref()),
        })
        .collect()
}

/// Collaborator environment binding all static ports, engine services, and measurement kit for
/// [`PipelineService`].
pub trait PipelineEnv: Send + Sync {
    /// Cross-file execution engine.
    type CrossFile: CrossFile<Host = RequestHosts, Instruments = Self::Instruments>;
    /// Per-file scan engine sharing the same table store and project population type.
    type Scan: Scan<
            Instruments = Self::Instruments,
            Store = <Self::CrossFile as CrossFile>::Store,
            Host = RequestHosts,
            Project = ProjectPopulation<
                <<Self::CrossFile as CrossFile>::Store as PackTables>::Packed,
                <Self::CrossFile as CrossFile>::Instruments,
                <Self::CrossFile as CrossFile>::Symbols,
                <Self::CrossFile as CrossFile>::Projector,
            >,
        >;
    /// Linked languages port.
    type Language: LanguagePort<Instruments = Self::Instruments>;
    /// Rule-group loading port.
    type Load: LoadOutboundPort;
    /// Repository file corpus port.
    type Corpus: CorpusOutboundPort;
    /// Path glob compiler and matcher port.
    type PathGlobs: PathGlobsOutboundPort;
    /// Persistent cross-run findings cache port.
    type Cache: CacheOutboundPort;
    /// Round measurement tally sink port.
    type SessionReport: SessionReportOutboundPort;
    /// Refused-query span attribution port.
    type Refusal: RefusalOutboundPort;
    /// Worker pool scheduler port.
    type Scheduler: SchedulerOutboundPort;
    /// Measuring kit.
    type Instruments: Instruments;
}

/// Owned per-file project population shared between `CrossFile` and `Scan`.
type SlotPopulation<E> = <<E as PipelineEnv>::Scan as ScanWorkers>::Project;

/// Prepared per-file project population paired with its slot execution plan.
struct PlannedSlot<E>
where
    E: PipelineEnv,
{
    /// Populated per-file project tables for the slot.
    population: SlotPopulation<E>,
    /// Execution plan specifying scan bindings and closed cross-file rules.
    plan: SlotExecutionPlan,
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

impl<E: PipelineEnv> fmt::Debug for PipelineParts<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(PipelineParts))
            .finish_non_exhaustive()
    }
}

/// Application service owning the nine-step query execution pipeline and bounded `SessionCache`.
pub struct PipelineService<E: PipelineEnv> {
    /// Partition pending slots by their host relation schema.
    groups: AdmissionGroups<E::Instruments>,
    /// Merge disk and supplied sources before assigning file identifiers.
    overlays: OverlayMerger<E::Instruments>,
    /// Assign selected files to executable scan shards.
    shard_planner: ShardPlanner<E::Instruments>,
    /// Decode file and closed answers for one slot.
    slot_decoder: SlotDecoder<E::Instruments>,
    /// Hashes request project inputs into the key seed.
    projects: ProjectHasher<E::Instruments>,
    /// Derives the final kept scope key.
    scopes: ScopeHasher<E::Instruments>,
    /// Injected ports and engine services.
    parts: PipelineParts<E>,
    /// Owned bounded in-session admission cache (`SESSION_CACHE` cap).
    session: SessionCache,
    /// Per-rule duplicate-key retention policy (`OnePerKey` for lint, `EveryRow` for rows).
    row_keeping: RowKeeping,
    /// Whether unclaimed non-code files are surfaced in `QueryReport::unread`.
    unclaimed_policy: UnclaimedPolicy,
}

impl<E: PipelineEnv> fmt::Debug for PipelineService<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(PipelineService))
            .finish_non_exhaustive()
    }
}

/// File-project bridge answering overlay and supplied evidence before consulting `CorpusOutboundPort`.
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
    /// Recorder capturing physical disk observations for hit-time re-validation.
    observations: &'a DiskObservationLog,
}

impl<C: CorpusOutboundPort> FileProject for OverlayProject<'_, C> {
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
            let state = self.corpus.observe_entry(path);
            record_disk_observation(self.observations, path, state);
            state
        } else if self.given_inventory.completeness
            == ProjectInventoryCompleteness::CompleteWithinDeclaredScope
        {
            ObservedEntryState::Missing
        } else {
            ObservedEntryState::Unknown
        }
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: self.entry(Path::new(path.as_ref())),
                })
                .collect(),
        )
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        self.search_scope
    }
}

/// File-project bridge consulting `CorpusOutboundPort::observe_entry` directly for physical collection
/// and lazily reading deferred disk files for cross-file span location.
pub(super) struct PhysicalProject<'a, C> {
    /// Underlying corpus port.
    pub(super) corpus: &'a C,
    /// Search scope declared on the request.
    pub(super) search_scope: &'a ProjectSearchScope,
    /// Recorder capturing physical disk observations and lazy read failures.
    pub(super) observations: &'a DiskObservationLog,
    /// Admitted slot files sorted by path for stamped lazy reads and digest checks.
    pub(super) slot_files: &'a [HeldFile],
    /// Whether physical disk reads are permitted for this slot.
    pub(super) disk_access: DiskAccess,
    /// Per-file content digests computed during parallel scan for cross-file read verification.
    pub(super) scanned_digests: &'a BTreeMap<FileIndex, ContentDigest>,
}

impl<C: CorpusOutboundPort> FileProject for PhysicalProject<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        let state = self.corpus.observe_entry(path);
        record_disk_observation(self.observations, path, state);
        state
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: self.entry(Path::new(path.as_ref())),
                })
                .collect(),
        )
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        self.search_scope
    }
}

impl<C: CorpusOutboundPort> CrossFileSource for PhysicalProject<'_, C> {
    fn read_bytes(&self, path: SourcePath<'_>) -> ProjectSource {
        if self.disk_access == DiskAccess::GivenOnly {
            return ProjectSource::Unavailable;
        }
        let Ok(file_idx) = self
            .slot_files
            .binary_search_by(|held| held.path.as_ref().cmp(path.as_ref()))
        else {
            return ProjectSource::Unavailable;
        };
        let Some(held) = self.slot_files.get(file_idx) else {
            return ProjectSource::Unavailable;
        };
        let (entry_ref, expected_entry) = match &held.source {
            HeldSource::Resident(bytes) => {
                return ProjectSource::Bytes(Bytes::from(bytes.0.clone()));
            }
            HeldSource::OnDisk { entry, .. } => (CorpusEntry::from(entry), entry),
            HeldSource::Unavailable => return ProjectSource::Unavailable,
        };
        match self.corpus.read(entry_ref) {
            Ok(version) => {
                let file_key = FileIndex::from(file_idx);
                let stamp_changed =
                    stamp_matches(expected_entry, &version.stamp) == StampMatch::Changed;
                let digest_changed = self
                    .scanned_digests
                    .get(&file_key)
                    .is_some_and(|&expected| {
                        digest_bytes(EncodedSlice(version.bytes.as_ref())) != expected
                    });
                if stamp_changed || digest_changed {
                    let failure = HeldReadFailure {
                        kind: ReadFailureKind::Unstable,
                        reason: InputReadFailure::from(CHANGED_WHILE_READING_MESSAGE.to_owned()),
                    };
                    record_disk_read_failure(self.observations, file_key, failure);
                    return ProjectSource::Unavailable;
                }
                ProjectSource::Bytes(Bytes::from(version.bytes))
            }
            Err(err) => {
                record_disk_read_failure(
                    self.observations,
                    FileIndex::from(file_idx),
                    corpus_error_to_held_failure(err),
                );
                ProjectSource::Unavailable
            }
        }
    }
}

/// Active closed-rule project relation demand broken down into which languages actually need
/// per-file notes and which languages need manifest texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ClosedProjectNeeds {
    /// Languages whose `project` engine supplies at least one `needs_notes` project relation
    /// requested by an active closed rule.
    pub(super) notes_languages: BTreeSet<LanguageNumber>,
    /// Languages whose `project` engine supplies at least one project relation requested by an
    /// active closed rule (gating manifest forwarding).
    pub(super) manifest_languages: BTreeSet<LanguageNumber>,
}

/// Computes which languages need per-file notes and which need manifests from `closed_rules`.
pub(super) fn compute_closed_project_needs(
    closed_rules: &[ryo_engine::ClosedRule],
    programs: &Programs,
    connections: &[LanguageConnection<impl Instruments>],
) -> ClosedProjectNeeds {
    if closed_rules.is_empty() {
        return ClosedProjectNeeds::default();
    }
    let mut wanted_project_rels: BTreeSet<Relation> = BTreeSet::new();
    for closed in closed_rules {
        for base in program_bases(programs, closed.rule) {
            if let RelationLookup::Found(rel) =
                CatalogService.relation_named(NameRef::from(base.name.as_ref()))
                && CatalogService.scope_of(rel) == RowScope::Project
            {
                let _inserted = wanted_project_rels.insert(rel);
            }
        }
    }
    if wanted_project_rels.is_empty() {
        return ClosedProjectNeeds::default();
    }
    let mut needs = ClosedProjectNeeds::default();
    for (idx, conn) in connections.iter().enumerate() {
        let lang_num = LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        for &rel in &wanted_project_rels {
            if !matches!(conn.project().coverage(rel), Coverage::Absent(_)) {
                let _ins_manifest = needs.manifest_languages.insert(lang_num);
                if DescriptionService.needs_notes(rel) == RelationNotes::Needed {
                    let _ins_notes = needs.notes_languages.insert(lang_num);
                }
            }
        }
    }
    needs
}

/// Checks whether `path` is a manifest recognized by any language in `manifest_languages`.
fn wanted_manifest_role(
    path: &FilePath,
    manifest_languages: &BTreeSet<LanguageNumber>,
    connections: &[LanguageConnection<impl Instruments>],
) -> ManifestRole {
    if manifest_languages.is_empty() {
        return ManifestRole::NotManifest;
    }
    let spelling = path.as_ref();
    let file_name = Path::new(spelling)
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or(spelling);
    let basename = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let reads = manifest_languages.iter().any(|&lang_num| {
        connections
            .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            .is_some_and(|conn| {
                conn.project()
                    .manifest_names()
                    .iter()
                    .any(|manifest| <&str>::from(*manifest) == basename)
            })
    });
    if reads {
        ManifestRole::Manifest
    } else {
        ManifestRole::NotManifest
    }
}

/// Increments slot-level batch counters for one admitted program slot.
fn bump_slot_counters(counters: &mut BatchCounters, rule_count: Count, file_count: Count) {
    counters.programs = Count::from(usize::from(counters.programs).saturating_add(1_usize));
    counters.bindings =
        Count::from(usize::from(counters.bindings).saturating_add(usize::from(rule_count)));
    counters.sources =
        Count::from(usize::from(counters.sources).saturating_add(usize::from(file_count)));
}

/// Computes whether a scanned file needs project notes or manifest capture under `needs`.
fn project_notes_for_file(
    file_lang: FileLanguage,
    path: &FilePath,
    needs: &ClosedProjectNeeds,
    connections: &[LanguageConnection<impl Instruments>],
) -> ProjectNotes {
    let wants_notes = matches!(
        file_lang,
        FileLanguage::Claimed(lang_num) if needs.notes_languages.contains(&lang_num)
    );
    let manifest_role = wanted_manifest_role(path, &needs.manifest_languages, connections);
    if wants_notes || manifest_role == ManifestRole::Manifest {
        ProjectNotes::Wanted {
            manifest: manifest_role,
        }
    } else {
        ProjectNotes::Unwanted
    }
}

/// Borrowed inputs passed into parallel scan shard execution.
struct ScanRunContext<'a, E: PipelineEnv + 'a> {
    /// Admitted slot under execution.
    slot: &'a AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
    /// Loaded programs and screen requirements.
    loaded: &'a LoadedGroupState,
    /// Prepared host tables and bindings.
    plan: &'a SlotExecutionPlan,
    /// Linked language connections.
    connections: &'a [LanguageConnection<E::Instruments>],
    /// Prepared language metadata.
    prepared_languages: &'a [PreparedLanguage],
    /// Pre-recognized language per file ordinal.
    file_languages: &'a [FileLanguage],
    /// Deduplicated enabled-rule selections indexed by [`SelectionNumber`].
    selections: &'a [Vec<EnabledRule>],
    /// Interned selection ordinal per file ordinal.
    selection_per_file: &'a [SelectionNumber],
    /// Overlay-aware project file reader.
    overlay_project: &'a OverlayProject<'a, E::Corpus>,
    /// Single-element project population table slice.
    project_tables: &'a [<E::Scan as ScanWorkers>::Project],
    /// Selective per-language project note and manifest demand for active closed rules.
    closed_project_needs: &'a ClosedProjectNeeds,
}

/// Canonical sorted file-index set identifying a shared cross-file request group.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CrossFileFileSet(Vec<FileIndex>);

/// One cross-file request group sharing an identical sorted file-index selection.
struct CrossFileGroup {
    /// Sorted indices into the admitted slot's effective file list.
    files: Vec<FileIndex>,
    /// Closed rules evaluated over `files`.
    rules: Vec<ryo_engine::ClosedRule>,
    /// Assigned [`RequestPlace`] connecting scan handovers to this cross-file request.
    place: RequestPlace,
}

/// Partitioned cross-file request assignments and deduplicated groups for one slot.
struct GroupedCrossFileRequests {
    /// Request assignment per rule ordinal in the slot.
    rule_requests: Vec<RequestPlace>,
    /// Deduplicated cross-file request groups.
    groups: Vec<CrossFileGroup>,
}

/// Inputs passed into the cross-file evaluation phase.
struct CrossFileContext<'a, E: PipelineEnv> {
    /// Admitted slot under execution.
    slot: &'a AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
    /// Loaded programs for this slot.
    programs: &'a Programs,
    /// Prepared bindings and host tables.
    plan: &'a SlotExecutionPlan,
    /// Canonical sorted effective file paths.
    sorted_paths: &'a [FilePath],
    /// Physical project file reader.
    physical_project: &'a PhysicalProject<'a, E::Corpus>,
    /// Project repository authority.
    project_authority: ProjectAuthority<'a>,
    /// Root check status.
    root_check: ProjectRoot,
    /// Precomputed cross-file request groups.
    cf_groups: &'a [CrossFileGroup],
    /// Worker-time read failures observed when reading deferred disk files.
    read_failures: &'a BTreeMap<FileIndex, HeldReadFailure>,
}

/// Mutable per-worker accumulator threaded across files scanned in one worker batch.
struct WorkerBatchState<S: ryo_table::Tables, I> {
    /// Earliest failure seen by this worker in canonical file order.
    scan_failure: Option<WorkerScanFailure>,
    /// Reusable per-file answers scratch buffer.
    file_answers: FileAnswers<S>,
    /// Worker-local handover sealed at batch end.
    handover: Handover<S, I>,
    /// Accumulated per-worker scan counters.
    counters: ScanCounters,
    /// Number of physical on-disk reads performed by this worker.
    reads: Count,
    /// Worker-time read failures observed while reading deferred disk files.
    read_failures: Vec<WorkerReadFailure>,
    /// Per-file content digests computed in parallel by this worker when cross-file rules exist.
    file_digests: Vec<WorkerFileDigest>,
}

impl<S: ryo_table::Tables, I> WorkerBatchState<S, I> {
    /// Count all work, but retain answers only for files whose scans completed.
    fn finish_scan(
        &mut self,
        file_index: FileIndex,
        path: &FilePath,
        scan_res: ryo_engine::ScanResult,
    ) -> FileOutcomes<S> {
        accumulate_scan_counters(&mut self.counters, scan_res.counters);
        if let Err(error) = scan_res.status {
            if self
                .scan_failure
                .as_ref()
                .is_none_or(|previous| file_index < previous.file_index)
            {
                self.scan_failure = Some(WorkerScanFailure {
                    file_index,
                    reason: Message::from(format!("scan failed for `{}`: {error}", path.as_ref())),
                });
            }
            // Count the file as work performed even though its rows are discarded.
            self.file_answers.clear();
        }
        let mut sparse = Vec::new();
        for outcome in self.file_answers.rules.drain(..) {
            if matches!(
                &outcome.answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ) {
                continue;
            }
            sparse.push(outcome);
        }
        FileOutcomes {
            file_index: Count::from(usize::from(file_index)),
            outcomes: sparse,
        }
    }
}

/// Looks up a cached [`CachedProgramGroup`] entry in [`SessionCache`], promoting hits to MRU.
pub(crate) fn session_cache_get(
    cache: &SessionCache,
    key: DigestKey,
) -> Option<CachedProgramGroup> {
    let mut guard = cache.state.lock().unwrap_or_else(PoisonError::into_inner);
    let pos = guard.entries.iter().position(|entry| entry.key == key)?;
    let entry = guard.entries.remove(pos)?;
    let result = CachedProgramGroup {
        programs: entry.programs.clone(),
        requirements: Arc::clone(&entry.requirements),
    };
    guard.entries.push_back(entry);
    Some(result)
}

/// Inserts a loaded [`Programs`] and its shared [`ScreenRequirements`] into [`SessionCache`],
/// evicting the LRU entry past cap.
pub(crate) fn session_cache_put(
    cache: &SessionCache,
    key: DigestKey,
    programs: Programs,
    requirements: Arc<ScreenRequirements>,
) {
    let mut guard = cache.state.lock().unwrap_or_else(PoisonError::into_inner);
    guard.entries.retain(|entry| entry.key != key);
    if guard.entries.len() >= SESSION_CACHE {
        let _evicted = guard.entries.pop_front();
    }
    guard.entries.push_back(CachedAdmission {
        key,
        programs,
        requirements,
    });
}

/// Resolves the deterministic content digest for `catalog` using [`SessionCache`]'s bounded LRU
/// catalog-digest cache keyed by [`ryo_ryoql::CatalogIdentity`].
pub(crate) fn session_catalog_digest(
    cache: &SessionCache,
    catalog: &QueryModuleCatalog,
) -> ContentDigest {
    let identity = catalog_identity(catalog);
    {
        let mut guard = cache.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = guard
            .catalog_digests
            .iter()
            .position(|entry| entry.identity == identity)
            && let Some(entry) = guard.catalog_digests.remove(pos)
        {
            let digest = entry.digest;
            guard.catalog_digests.push_back(entry);
            return digest;
        }
    }
    let digest = catalog_digest(catalog);
    let mut guard = cache.state.lock().unwrap_or_else(PoisonError::into_inner);
    if !guard
        .catalog_digests
        .iter()
        .any(|entry| entry.identity == identity)
    {
        if guard.catalog_digests.len() >= SESSION_CACHE {
            let _evicted = guard.catalog_digests.pop_front();
        }
        guard
            .catalog_digests
            .push_back(CachedCatalogDigest { identity, digest });
    }
    digest
}

/// Builds ordered [`ScopeRuleSeed`] entries for `specs`, resolving each distinct module catalog's
/// digest through `session` at most once.
fn build_cached_scope_rules(
    session: &SessionCache,
    specs: &[AdmittedRuleSpec],
) -> Vec<ScopeRuleSeed> {
    build_scope_rules_with(specs, |catalog| session_catalog_digest(session, catalog))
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

/// Records one physical disk observation into `log`, capped at [`DISK_OBSERVATION_LOG`].
fn record_disk_observation(log: &DiskObservationLog, path: &Path, state: ObservedEntryState) {
    let mut guard = log.inner.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(raw) = path.to_str() {
        let key = FilePath::from(raw.to_owned());
        if guard.entries.contains_key(&key) || guard.entries.len() < DISK_OBSERVATION_LOG {
            let _prev = guard.entries.insert(key, state);
        } else {
            guard.completeness = ObservationCompleteness::UnrecordableSeen;
        }
    } else {
        guard.completeness = ObservationCompleteness::UnrecordableSeen;
    }
}

/// Records one cross-file lazy on-disk read failure or digest mismatch under the bounded log cap.
fn record_disk_read_failure(
    log: &DiskObservationLog,
    file_index: FileIndex,
    failure: HeldReadFailure,
) {
    let mut guard = log.inner.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.read_failures.contains_key(&file_index)
        || guard.read_failures.len() < DISK_OBSERVATION_LOG
    {
        let _inserted = guard.read_failures.entry(file_index).or_insert(failure);
    } else {
        guard.completeness = ObservationCompleteness::UnrecordableSeen;
    }
}

/// Merges recorded cross-file lazy read failures into `worker_failures` without overwriting
/// scan-time failures.
fn merge_disk_read_failures(
    log: &DiskObservationLog,
    worker_failures: &mut BTreeMap<FileIndex, HeldReadFailure>,
) {
    let mut guard = log.inner.lock().unwrap_or_else(PoisonError::into_inner);
    for (file_index, failure) in std::mem::take(&mut guard.read_failures) {
        let _inserted = worker_failures.entry(file_index).or_insert(failure);
    }
}

/// Classifies every admitted slot file's language in slot order.
fn classify_slot_languages(
    files: &[HeldFile],
    source_language: ResolvedSourceLanguage,
    connections: &[LanguageConnection<impl Instruments>],
) -> Vec<FileLanguage> {
    files
        .iter()
        .map(|held| {
            file_language_for(
                SourcePath::from(held.path.as_ref()),
                source_language,
                connections,
            )
        })
        .collect()
}

/// Extracts recorded disk observations in deterministic path order.
fn finish_disk_observations(log: &DiskObservationLog) -> FinishedObservations {
    let guard = log.inner.lock().unwrap_or_else(PoisonError::into_inner);
    FinishedObservations {
        entries: guard
            .entries
            .iter()
            .map(|(path, &state)| EntryObservation {
                path: path.clone(),
                state,
            })
            .collect(),
        completeness: guard.completeness,
    }
}

/// Maps an outbound [`FileExecutable`] to its engine flag and cache tag.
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

/// Maps an optional [`HeldReadFailure`] to its cache-key [`ReadStateTag`].
const fn read_state_tag(failure: Option<&HeldReadFailure>) -> ReadStateTag {
    match failure {
        None => ReadStateTag(0_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::Missing,
            ..
        }) => ReadStateTag(1_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::Unreadable,
            ..
        }) => ReadStateTag(2_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::Unstable,
            ..
        }) => ReadStateTag(3_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::TooLarge,
            ..
        }) => ReadStateTag(4_u8),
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

/// Extracts base paths, walk unreadables, and stamped entries from a [`CorpusInventory`].
fn extract_inventory(inventory: CorpusInventory) -> ExtractedInventory {
    let mut out_paths = Vec::new();
    let mut unread = Vec::new();
    let mut entries = BTreeMap::new();
    let items = match inventory {
        CorpusInventory::Listed { paths, overlay } => {
            out_paths.extend_from_slice(paths.as_ref());
            overlay
        }
        CorpusInventory::Walked(items) => items,
    };
    for item in items {
        match item {
            CorpusInput::Available(entry) => {
                let path = match &entry {
                    OwnedCorpusEntry::Listed(path) => path.clone(),
                    OwnedCorpusEntry::Stamped(stamped) => stamped.path.clone(),
                };
                out_paths.push(path.clone());
                let _prev = entries.insert(path, entry);
            }
            CorpusInput::ReadFailed { entry, reason } => {
                let path = match entry {
                    OwnedCorpusEntry::Listed(path) => path,
                    OwnedCorpusEntry::Stamped(stamped) => stamped.path,
                };
                unread.push(Unread { path, reason });
            }
            CorpusInput::Unreadable { path, reason } => unread.push(Unread { path, reason }),
        }
    }
    ExtractedInventory {
        paths: out_paths,
        unread,
        entries,
    }
}

/// Merges walk unreadables into a completed report without duplicating existing entries,
/// keeping `report.unread` deterministically sorted by path.
pub(super) fn merge_walk_unread(report: &mut QueryReport, walk_unread: &[Unread]) {
    for entry in walk_unread {
        if !report.unread.contains(entry) {
            report.unread.push(entry.clone());
        }
    }
    report
        .unread
        .sort_by(|left, right| left.path.cmp(&right.path));
    report.unread.dedup();
}

/// Encodes one completed report into a [`KeptEntry`] queued for `CacheOutboundPort::keep`.
fn push_kept_entry<G>(
    slot: &AdmittedSlot<G>,
    report: &QueryReport,
    observed_entries: Vec<EntryObservation>,
    entries: &mut Vec<KeptEntry>,
) {
    let payload = ScopePayload {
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
        observed_entries,
    };
    entries.push(KeptEntry {
        key: slot.scope_key,
        scope: KeptScope {
            whole: KeptRecord::from(encode_payload(&payload).0),
        },
    });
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
    tally.requirement_programs = counters.requirement_programs;
    tally.requirement_bindings = counters.requirement_bindings;
    tally.bound_proofs = counters.bound_proofs;
    for (reason, count) in &counters.cache_reasons {
        let prev = tally.reasons.get(reason).copied().unwrap_or_default();
        let _old = tally.reasons.insert(
            reason.clone(),
            Count::from(usize::from(prev).saturating_add(usize::from(*count))),
        );
    }
}

/// Merges one shard's [`ScanCounters`] into `counters`.
fn merge_scan_counters(counters: &mut BatchCounters, scan: ScanCounters) {
    counters.files =
        Count::from(usize::from(counters.files).saturating_add(usize::from(scan.files_lent)));
    counters.skipped = Count::from(
        usize::from(counters.skipped)
            .saturating_add(usize::try_from(u64::from(scan.skipped)).unwrap_or(usize::MAX)),
    );
    counters.evaluated = Count::from(
        usize::from(counters.evaluated)
            .saturating_add(usize::try_from(u64::from(scan.evaluated)).unwrap_or(usize::MAX)),
    );
    counters.productive = Count::from(
        usize::from(counters.productive)
            .saturating_add(usize::try_from(u64::from(scan.productive)).unwrap_or(usize::MAX)),
    );
    counters.refused_files = Count::from(
        usize::from(counters.refused_files)
            .saturating_add(usize::try_from(u64::from(scan.refused)).unwrap_or(usize::MAX)),
    );
    counters.certified = Count::from(
        usize::from(counters.certified)
            .saturating_add(usize::try_from(u64::from(scan.certified)).unwrap_or(usize::MAX)),
    );
    counters.empty = Count::from(
        usize::from(counters.empty)
            .saturating_add(usize::try_from(u64::from(scan.empty)).unwrap_or(usize::MAX)),
    );
    counters.literal_positions = Count::from(
        usize::from(counters.literal_positions).saturating_add(usize::from(scan.literal_positions)),
    );
    counters.distinct_pairs = Count::from(
        usize::from(counters.distinct_pairs).saturating_add(usize::from(scan.distinct_pairs)),
    );
    counters.visit_projects = Count::from(
        usize::from(counters.visit_projects).saturating_add(usize::from(scan.visit_projects)),
    );
    counters.step_runs = Count::from(
        usize::from(counters.step_runs)
            .saturating_add(usize::try_from(u64::from(scan.step_runs)).unwrap_or(usize::MAX)),
    );
    counters.nodes_made = Count::from(
        usize::from(counters.nodes_made)
            .saturating_add(usize::try_from(u64::from(scan.nodes_made)).unwrap_or(usize::MAX)),
    );
}

/// Resolves missing slots and records refusal reasons into `tally`.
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

/// Extracts [`AdmittedRuleSpec`] entries from `request` in rule-map order.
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

/// Computes a deterministic domain-separated digest of a file's observed [`Stamp`] for
/// stat-based cache admission without reading file bytes serially.
fn digest_stamp(stamp: &Stamp) -> ContentDigest {
    let mut buf = [0_u8; STAMP_DIGEST_BUFFER_BYTES];
    let mut pos = 0_usize;
    let mut push = |slice: EncodedSlice<'_>| {
        let end = pos.saturating_add(slice.0.len());
        if let Some(slot) = buf.get_mut(pos..end) {
            slot.copy_from_slice(slice.0);
            pos = end;
        }
    };
    push(EncodedSlice(STAMP_DIGEST_DOMAIN));
    match stamp.origin {
        FileOrigin::Disk {
            identity,
            modified,
            changed,
            mode,
        } => {
            push(EncodedSlice(&[0_u8]));
            push(EncodedSlice(&u64::from(identity.device).to_le_bytes()));
            push(EncodedSlice(&u64::from(identity.inode).to_le_bytes()));
            push(EncodedSlice(&u64::from(modified).to_le_bytes()));
            push(EncodedSlice(&u64::from(changed).to_le_bytes()));
            match mode {
                DiskMode::Posix(bits) => {
                    push(EncodedSlice(&[0_u8]));
                    push(EncodedSlice(&u32::from(bits).to_le_bytes()));
                }
                DiskMode::Unsupported => push(EncodedSlice(&[1_u8])),
            }
        }
        FileOrigin::Given => push(EncodedSlice(&[1_u8])),
    }
    push(EncodedSlice(&u64::from(stamp.size).to_le_bytes()));
    let exec_byte = match stamp.executable {
        FileExecutable::PosixNotExecutable => 0_u8,
        FileExecutable::PosixExecutable => 1_u8,
        FileExecutable::Unknown => 2_u8,
        FileExecutable::Unsupported => 3_u8,
    };
    push(EncodedSlice(&[exec_byte]));
    digest_bytes(EncodedSlice(buf.get(..pos).unwrap_or(&buf)))
}

/// Returns whether an observed post-read [`Stamp`] agrees with the admission-time entry stamp.
fn stamp_matches(entry: &OwnedCorpusEntry, observed: &Stamp) -> StampMatch {
    match entry {
        OwnedCorpusEntry::Stamped(expected) if expected.stamp != *observed => StampMatch::Changed,
        OwnedCorpusEntry::Stamped(_) | OwnedCorpusEntry::Listed(_) => StampMatch::Matched,
    }
}

/// Extracts POSIX permission mode bits from a [`Stamp`], defaulting to `0` when unsupported.
const fn mode_bits_from_stamp(stamp: &Stamp) -> FileModeBits {
    match stamp.origin {
        FileOrigin::Disk {
            mode: DiskMode::Posix(bits),
            ..
        } => FileModeBits(bits.0),
        FileOrigin::Disk {
            mode: DiskMode::Unsupported,
            ..
        }
        | FileOrigin::Given => FileModeBits(0_u32),
    }
}

/// Classifies a [`CorpusError`] into a [`HeldReadFailure`] preserving failure kind and wording.
fn corpus_error_to_held_failure(err: CorpusError) -> HeldReadFailure {
    let (kind, reason) = match err {
        CorpusError::Missing { reason, .. } => {
            (ReadFailureKind::Missing, InputReadFailure::from(reason))
        }
        err @ CorpusError::Unreadable { .. } => (
            ReadFailureKind::Unreadable,
            InputReadFailure::from(err.to_string()),
        ),
        err @ CorpusError::Unstable { .. } => (
            ReadFailureKind::Unstable,
            InputReadFailure::from(err.to_string()),
        ),
        err @ CorpusError::TooLarge { .. } => (
            ReadFailureKind::TooLarge,
            InputReadFailure::from(err.to_string()),
        ),
    };
    HeldReadFailure { kind, reason }
}

/// Maps a [`HeldReadFailure`] into its corresponding [`FileRead`] failure variant.
fn failure_to_file_read(failure: &HeldReadFailure) -> FileRead<'_> {
    match failure.kind {
        ReadFailureKind::Missing => FileRead::Missing(&failure.reason),
        ReadFailureKind::Unreadable | ReadFailureKind::Unstable | ReadFailureKind::TooLarge => {
            FileRead::Unreadable(&failure.reason)
        }
    }
}

/// Maps a resident or failed [`HeldFile`] (non-`OnDisk`) to a [`FileRead`] view for scanning.
fn held_file_read(held: &HeldFile) -> FileRead<'_> {
    match (&held.source, &held.failure) {
        (HeldSource::Resident(bytes), _) => FileRead::Available {
            bytes: EngineFileBytes::from(bytes.0.as_slice()),
            executable: held.executable,
        },
        (_, Some(failure)) => failure_to_file_read(failure),
        (HeldSource::OnDisk { .. }, None) => {
            debug_assert!(
                false,
                "OnDisk HeldFile without admission failure must be read via read_shard_file_on_disk"
            );
            FileRead::Available {
                bytes: EngineFileBytes::from(&[][..]),
                executable: held.executable,
            }
        }
        (HeldSource::Unavailable, None) => FileRead::Available {
            bytes: EngineFileBytes::from(&[][..]),
            executable: held.executable,
        },
    }
}

/// Maps slot [`HeldFile`]s and worker-time read failures into [`RequestFile`] entries for cross-file evaluation.
fn build_request_files<'a>(
    files: &'a [HeldFile],
    worker_failures: &'a BTreeMap<FileIndex, HeldReadFailure>,
) -> Vec<RequestFile<'a>> {
    files
        .iter()
        .enumerate()
        .map(|(idx, held)| {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let effective_failure = held
                .failure
                .as_ref()
                .or_else(|| worker_failures.get(&FileIndex::from(idx)));
            if let Some(failure) = effective_failure {
                return match failure.kind {
                    ReadFailureKind::Unreadable
                    | ReadFailureKind::Unstable
                    | ReadFailureKind::TooLarge => RequestFile::Unread {
                        file: file_id,
                        refused: ryo_language::Refused {
                            path: held.path.clone(),
                            reason: ToolMessage::from(String::from(failure.reason.clone())),
                        },
                    },
                    ReadFailureKind::Missing => RequestFile::Absent {
                        file: file_id,
                        path: SourcePath::from(held.path.as_ref()),
                    },
                };
            }
            match &held.source {
                HeldSource::Resident(bytes) => RequestFile::Read {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                    bytes: EngineFileBytes::from(bytes.0.as_slice()),
                },
                HeldSource::OnDisk { .. } => RequestFile::OnDisk {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                },
                HeldSource::Unavailable => RequestFile::Absent {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                },
            }
        })
        .collect()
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

impl<E: PipelineEnv> PipelineService<E> {
    /// Builds a [`PipelineService`] from its injected collaborators and empty `SessionCache`.
    #[must_use = "call execute() on the constructed PipelineService"]
    pub fn new(parts: PipelineParts<E>) -> Self {
        Self::new_with_policy(parts, RowKeeping::OnePerKey, UnclaimedPolicy::Ignore)
    }

    /// Builds a [`PipelineService`] with explicit [`RowKeeping`] and [`UnclaimedPolicy`].
    #[must_use = "call execute() on the constructed PipelineService"]
    pub(crate) fn new_with_policy(
        parts: PipelineParts<E>,
        row_keeping: RowKeeping,
        unclaimed_policy: UnclaimedPolicy,
    ) -> Self {
        Self {
            groups: AdmissionGroups::new(parts.instruments.clone()),
            overlays: OverlayMerger::new(parts.instruments.clone()),
            shard_planner: ShardPlanner::new(parts.instruments.clone()),
            slot_decoder: SlotDecoder::new(parts.instruments.clone()),
            projects: ProjectHasher::new(parts.instruments.clone()),
            scopes: ScopeHasher::new(parts.instruments.clone()),
            parts,
            session: SessionCache::default(),
            row_keeping,
            unclaimed_policy,
        }
    }

    /// Derives the deterministic [`KeptKey`] for one admitted slot, destructuring
    /// [`CorpusQueryRequest`] exhaustively so adding any field forces explicit keying review.
    fn compute_scope_key(
        &self,
        listed: &ListedSlot,
        rule_seeds: Vec<ScopeRuleSeed>,
        prepared_languages: &[PreparedLanguage],
        file_seeds: Vec<FileKeySeed>,
    ) -> KeptKey {
        let CorpusQueryRequest {
            project_inputs,
            given_project_inventory,
            source_language,
            root: _root_path,
            project_search_scope,
            rules: _rules,
            files,
            hosted,
            corpus,
            beside: _beside,
        } = &listed.request;

        let project_key = ProjectKeyInputs {
            repository: match &project_inputs.repository {
                RepositorySource::FromCorpus => ProjectRepositoryKey::FromCorpus,
                RepositorySource::Given => ProjectRepositoryKey::Given,
                RepositorySource::Disk(dir) => ProjectRepositoryKey::Disk(EncodedPayload(
                    dir.as_os_str().as_encoded_bytes().to_vec(),
                )),
            },
            inventory: match &project_inputs.inventory {
                ClosedInventory::FromCorpus => ClosedInventoryKey::FromCorpus,
                ClosedInventory::Listed(paths) => ClosedInventoryKey::Listed(paths.as_ref()),
            },
            given_project_inventory,
            project_search_scope,
            corpus_mode: match corpus {
                Corpus::Given(_) => CorpusModeKey::Given,
                Corpus::Disk(CorpusListing::Walked) => CorpusModeKey::DiskWalked,
                Corpus::Disk(CorpusListing::Listed(_)) => CorpusModeKey::DiskListed,
            },
        };
        let scope_seed = ScopeKeySeed {
            languages: language_seeds_from(prepared_languages),
            source_language: match source_language {
                SourceLanguage::Recognized => SeedText::from(RECOGNIZED_LANGUAGE_SEED),
                SourceLanguage::Named(name) => SeedText::from(name.as_ref()),
            },
            root: SeedText::from(listed.root.as_ref()),
            rules: rule_seeds,
            globs: files
                .iter()
                .map(|glob| SeedText::from(glob.as_ref()))
                .collect(),
            hosted: hosted.iter().map(host_relation_digest).collect(),
            project_digest: self.projects.digest_project_inputs(&project_key),
            files: file_seeds,
        };
        KeptKey::from(self.scopes.derive_scope_key(&scope_seed).0)
    }

    /// Executes one batch of [`CorpusQueryRequest`]s through the nine-step pipeline.
    pub fn execute(
        &self,
        requests: Vec<CorpusQueryRequest>,
    ) -> Vec<Result<QueryReport, PipelineError>> {
        self.execute_checked(requests, || Ok::<(), ()>(())).results
    }

    /// Executes one batch and invokes `before_publish` prior to persisting newly computed scopes,
    /// suppressing cache publication when the gate returns `Err`.
    pub(crate) fn execute_checked<G, E2>(
        &self,
        requests: Vec<CorpusQueryRequest>,
        before_publish: G,
    ) -> CheckedBatchResult<E2>
    where
        G: FnOnce() -> Result<(), E2> + Send,
        E2: Send,
    {
        if requests.is_empty() {
            return CheckedBatchResult {
                results: Vec::new(),
                publish_gate: before_publish(),
            };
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
        let mut gate_result: Option<Result<(), E2>> = None;
        if listed_slots.is_empty() {
            gate_result = Some(before_publish());
        } else {
            match self
                .parts
                .scheduler
                .on_owner(|| self.run_runnable_batch(listed_slots, before_publish))
            {
                Ok(batch_output) => {
                    apply_round_counters(&mut tally, &batch_output.counters);
                    gate_result = Some(batch_output.publish_gate);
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
        let finalized = finalize_batch_results(results, &mut tally);
        self.parts.session_report.round(&tally);
        self.parts
            .instruments
            .outcome(batch_point, OutcomeName::from(QueryOutcome::EpochComplete));
        self.parts.instruments.leave(
            batch_start,
            &[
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
            ],
        );
        CheckedBatchResult {
            results: finalized.results,
            publish_gate: gate_result.unwrap_or(Ok(())),
        }
    }

    /// Walks or merges each request's inventory on the calling thread, canonicalizing effective
    /// paths into [`SortedPaths`] before admission, `FileId` assignment, and glob selection.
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
                    let merged = self
                        .overlays
                        .merge_overlays(&[], &given_entries, &beside_entries);
                    listed_slots.push(ListedSlot {
                        slot: ScopeIndex::from(slot),
                        request,
                        root,
                        paths: SortedPaths::from(merged.paths),
                        overlays: merged.effective,
                        disk_access: DiskAccess::GivenOnly,
                        walk_unread: Vec::new(),
                        walk_entries: BTreeMap::new(),
                    });
                }
                Corpus::Disk(listing) => match self.parts.corpus.inventory(listing.clone()) {
                    Ok(inventory) => {
                        let extracted = extract_inventory(inventory);
                        let merged =
                            self.overlays
                                .merge_overlays(&extracted.paths, &[], &beside_entries);
                        listed_slots.push(ListedSlot {
                            slot: ScopeIndex::from(slot),
                            request,
                            root,
                            paths: SortedPaths::from(merged.paths),
                            overlays: merged.effective,
                            disk_access: DiskAccess::Permitted,
                            walk_unread: extracted.unread,
                            walk_entries: extracted.entries,
                        });
                    }
                    Err(err) => {
                        if let Some(cell) = results.get_mut(slot) {
                            *cell = Some(Err(PipelineError::Io {
                                what: Port::Corpus,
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
    fn run_runnable_batch<G, E2>(
        &self,
        listed_slots: Vec<ListedSlot>,
        before_publish: G,
    ) -> RunnableBatchOutput<E2>
    where
        G: FnOnce() -> Result<(), E2>,
    {
        let connections = self.parts.language.connections();
        let prepared_languages = prepare_languages(connections);
        let mut counters = BatchCounters::default();
        let mut answers = Vec::with_capacity(listed_slots.len());
        let mut admitted = Vec::with_capacity(listed_slots.len());
        for slot_data in listed_slots {
            let slot_idx = slot_data.slot;
            match self.admit_slot(slot_data, connections, &prepared_languages) {
                Ok(ready) => admitted.push(ready),
                Err(err) => answers.push(SlotAnswer {
                    slot: slot_idx,
                    answer: Err(err),
                }),
            }
        }
        if admitted.is_empty() {
            return RunnableBatchOutput {
                answers,
                counters,
                publish_gate: before_publish(),
            };
        }
        let pending = self.lookup_kept_slots(admitted, &mut answers, &mut counters);
        if pending.is_empty() {
            return RunnableBatchOutput {
                answers,
                counters,
                publish_gate: before_publish(),
            };
        }
        let mut pending_entries = Vec::new();
        answers.extend(self.execute_pending_slots(
            &pending,
            connections,
            &prepared_languages,
            &mut counters,
            &mut pending_entries,
        ));
        let publish_gate = before_publish();
        let keep_point = PointName::from(QueryPoint::Keep);
        let keep_start = self.parts.instruments.enter(keep_point);
        let published_count = if publish_gate.is_ok() && !pending_entries.is_empty() {
            let count = pending_entries.len();
            match self.parts.cache.keep(&Kept {
                scopes: pending_entries,
            }) {
                Ok(()) => count,
                Err(err) => {
                    self.parts
                        .instruments
                        .outcome(keep_point, OutcomeName::from(QueryOutcome::Refused));
                    let key = SessionFailureReason::from(err.to_string());
                    let prev = counters
                        .cache_reasons
                        .get(&key)
                        .copied()
                        .unwrap_or_default();
                    let _old = counters
                        .cache_reasons
                        .insert(key, Count::from(usize::from(prev).saturating_add(1_usize)));
                    0_usize
                }
            }
        } else {
            if publish_gate.is_err() && !pending_entries.is_empty() {
                self.parts
                    .instruments
                    .outcome(keep_point, OutcomeName::from(QueryOutcome::Refused));
            }
            0_usize
        };
        self.parts.instruments.leave(
            keep_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(published_count).unwrap_or(u64::MAX)),
            }],
        );
        RunnableBatchOutput {
            answers,
            counters,
            publish_gate,
        }
    }

    /// Reads the cache once, serves valid hits, and degrades cache read errors to misses.
    fn lookup_kept_slots(
        &self,
        admitted: Vec<AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>>,
        answers: &mut Vec<SlotAnswer>,
        counters: &mut BatchCounters,
    ) -> Vec<AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>> {
        let kept_point = PointName::from(QueryPoint::Kept);
        let kept_start = self.parts.instruments.enter(kept_point);
        let snapshot = match self.parts.cache.read() {
            Ok(kept) => kept,
            Err(cache_err) => {
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Refused));
                let key = SessionFailureReason::from(cache_err.to_string());
                let prev = counters
                    .cache_reasons
                    .get(&key)
                    .copied()
                    .unwrap_or_default();
                let _old = counters
                    .cache_reasons
                    .insert(key, Count::from(usize::from(prev).saturating_add(1_usize)));
                self.parts.instruments.leave(kept_start, &[]);
                return admitted;
            }
        };
        let mut pending = Vec::new();
        let mut cache_hits = 0_usize;
        for item in admitted {
            let Some(entry) = snapshot
                .scopes
                .iter()
                .rev()
                .find(|entry| entry.key == item.scope_key)
            else {
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Missing));
                pending.push(item);
                continue;
            };
            let Ok(payload) = decode_payload(EncodedSlice(entry.scope.whole.as_ref())) else {
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Corrupt));
                pending.push(item);
                continue;
            };
            let obs_valid = payload.observed_entries.is_empty()
                || (item.listed.disk_access == DiskAccess::Permitted
                    && payload.observed_entries.iter().all(|obs| {
                        self.parts
                            .corpus
                            .observe_entry(Path::new(obs.path.as_ref()))
                            == obs.state
                    }));
            if !obs_valid {
                self.parts
                    .instruments
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Missing));
                pending.push(item);
                continue;
            }
            cache_hits = cache_hits.saturating_add(1_usize);
            self.parts
                .instruments
                .outcome(kept_point, OutcomeName::from(QueryOutcome::Found));
            let mut report = QueryReport {
                rows: payload.emitted_rows,
                unread: payload
                    .unread_files
                    .into_iter()
                    .map(|record| Unread {
                        path: record.path,
                        reason: ReadFailure::from(String::from(record.failure)),
                    })
                    .collect(),
                unknowns: payload.partial_unknowns,
                skipped: payload.skipped_rules,
            };
            merge_walk_unread(&mut report, &item.listed.walk_unread);
            answers.push(SlotAnswer {
                slot: item.listed.slot,
                answer: Ok(report),
            });
        }
        self.parts.instruments.leave(
            kept_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(cache_hits).unwrap_or(u64::MAX)),
            }],
        );
        pending
    }

    /// Admits one listed slot, compiles globs, stat-admits effective file versions, and computes its key.
    fn admit_slot(
        &self,
        listed: ListedSlot,
        connections: &[LanguageConnection<E::Instruments>],
        prepared_languages: &[PreparedLanguage],
    ) -> Result<AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>, PipelineError>
    {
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
        let canonical_paths = listed.paths.as_ref();
        let persistence = self.parts.cache.persistence();
        let mut files = Vec::with_capacity(canonical_paths.len());
        let mut file_seeds = if persistence == CachePersistence::Active {
            Vec::with_capacity(canonical_paths.len())
        } else {
            Vec::new()
        };
        for path in canonical_paths {
            let held = self.read_effective_file(path, &listed);
            if persistence == CachePersistence::Active {
                file_seeds.push(FileKeySeed {
                    path: held.path.clone(),
                    mode: held.mode_bits,
                    executable: held.executable_tag,
                    read_state: read_state_tag(held.failure.as_ref()),
                    content: held.content,
                });
            }
            files.push(held);
        }
        let rule_seeds = build_cached_scope_rules(&self.session, &specs);
        let scope_key = if persistence == CachePersistence::Active {
            self.compute_scope_key(&listed, rule_seeds.clone(), prepared_languages, file_seeds)
        } else {
            KeptKey::default()
        };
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
            rule_seeds,
            observations,
            request_globs: compiled_globs.request,
            rule_globs: compiled_globs.rules,
            files,
            scope_key,
        })
    }

    /// Compiles request-level and per-rule include/exclude globs via `PathGlobsOutboundPort`.
    fn compile_slot_globs(
        &self,
        request: &CorpusQueryRequest,
    ) -> Result<CompiledSlotGlobs<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>, PipelineError>
    {
        let globs_start = self
            .parts
            .instruments
            .enter(PointName::from(QueryPoint::Globs));
        let compile_one = |globs: &[crate::outbound::path_globs::types::Glob]| {
            self.parts
                .path_globs
                .compile(globs)
                .map_err(|err| PipelineError::Execution {
                    reason: Message::from(err.to_string()),
                })
        };
        let res = (|| {
            let request_globs = compile_one(&request.files)?;
            let mut rules = Vec::with_capacity(request.rules.len());
            for named in request.rules.values() {
                rules.push(RuleGlobs {
                    include: compile_one(&named.include)?,
                    exclude: compile_one(&named.exclude)?,
                });
            }
            Ok(CompiledSlotGlobs {
                request: request_globs,
                rules,
            })
        })();
        self.parts.instruments.leave(globs_start, &[]);
        res
    }

    /// Admits one statted or walked [`StampedEntry`]: rejects files exceeding
    /// [`MAX_READ_FILE_BYTES`] upfront, hashes in-memory `FileOrigin::Given` bytes directly so
    /// same-size in-memory edits never collide in cache, and stat-admits `FileOrigin::Disk` files
    /// without serial disk reads.
    fn admit_stamped(&self, path: &FilePath, stamped: StampedEntry) -> HeldFile {
        let stamp = stamped.stamp;
        if u64::from(stamp.size) > MAX_READ_FILE_BYTES {
            return HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(corpus_error_to_held_failure(CorpusError::TooLarge {
                    path: path.clone(),
                    size: stamp.size,
                })),
                executable: to_engine_executable(stamp.executable),
                mode_bits: mode_bits_from_stamp(&stamp),
                executable_tag: executable_tag(stamp.executable),
                content: digest_bytes(EncodedSlice(&[])),
            };
        }
        if matches!(stamp.origin, FileOrigin::Given) {
            return match self.parts.corpus.read(CorpusEntry::Stamped(&stamped)) {
                Ok(version) => {
                    let bytes = version.bytes.as_ref().to_vec();
                    let content = digest_bytes(EncodedSlice(&bytes));
                    HeldFile {
                        path: path.clone(),
                        source: HeldSource::Resident(HeldBytes(bytes)),
                        failure: None,
                        executable: to_engine_executable(version.stamp.executable),
                        mode_bits: mode_bits_from_stamp(&version.stamp),
                        executable_tag: executable_tag(version.stamp.executable),
                        content,
                    }
                }
                Err(err) => HeldFile {
                    path: path.clone(),
                    source: HeldSource::Unavailable,
                    failure: Some(corpus_error_to_held_failure(err)),
                    executable: EngineExecutable::NotExecutable,
                    mode_bits: FileModeBits(0_u32),
                    executable_tag: ExecutableFlagTag(2_u8),
                    content: digest_bytes(EncodedSlice(&[])),
                },
            };
        }
        HeldFile {
            path: path.clone(),
            source: HeldSource::OnDisk {
                entry: OwnedCorpusEntry::Stamped(stamped),
                length: ByteLength::from(u64::from(stamp.size)),
            },
            failure: None,
            executable: to_engine_executable(stamp.executable),
            mode_bits: mode_bits_from_stamp(&stamp),
            executable_tag: executable_tag(stamp.executable),
            content: digest_stamp(&stamp),
        }
    }

    /// Admits one effective file version from overlay or `CorpusOutboundPort` via stat-only metadata,
    /// keeping only overlays and in-memory `Given` entries resident and deferring all disk reads
    /// to parallel workers.
    fn read_effective_file(&self, path: &FilePath, listed: &ListedSlot) -> HeldFile {
        if let Some(overlay) = listed.overlays.get(path) {
            let bytes = overlay.source.as_ref().as_bytes().to_vec();
            let content = digest_bytes(EncodedSlice(&bytes));
            let exec_tag = match overlay.permission {
                EngineExecutable::Executable => ExecutableFlagTag(1_u8),
                EngineExecutable::NotExecutable => ExecutableFlagTag(0_u8),
            };
            return HeldFile {
                path: path.clone(),
                source: HeldSource::Resident(HeldBytes(bytes)),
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
                source: HeldSource::Unavailable,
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
        if let Some(OwnedCorpusEntry::Stamped(stamped)) = listed.walk_entries.get(path) {
            return self.admit_stamped(path, stamped.clone());
        }
        match self.parts.corpus.stat(path) {
            Ok(FileStat::Found(stamped)) => self.admit_stamped(path, stamped),
            Ok(FileStat::Missing) => HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Missing,
                    reason: InputReadFailure::from(MISSING_SOURCE_MESSAGE.to_owned()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: digest_bytes(EncodedSlice(&[])),
            },
            Ok(FileStat::NotAFile(_)) => HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Unreadable,
                    reason: InputReadFailure::from(NOT_A_FILE_MESSAGE.to_owned()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: digest_bytes(EncodedSlice(&[])),
            },
            Err(err) => HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(corpus_error_to_held_failure(err)),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: digest_bytes(EncodedSlice(&[])),
            },
        }
    }

    /// Loads missing rule groups once, executes slots, and queues cache entries BEFORE merging
    /// walk-time unread records.
    fn execute_pending_slots(
        &self,
        pending: &[AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>],
        connections: &[LanguageConnection<E::Instruments>],
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
        entries: &mut Vec<KeptEntry>,
    ) -> Vec<SlotAnswer> {
        let mut loaded_groups = self.load_pending_groups(pending, prepared_languages);
        let mut results = Vec::with_capacity(pending.len());
        for (pending_idx, slot) in pending.iter().enumerate() {
            if let Some(refusal) = loaded_groups.refusals.remove(&SlotIndex::from(pending_idx)) {
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(refusal),
                });
                continue;
            }
            if slot.specs.is_empty() {
                let mut report = QueryReport::default();
                let has_unstable = slot.files.iter().any(|held| {
                    held.failure
                        .as_ref()
                        .is_some_and(|failure| failure.kind == ReadFailureKind::Unstable)
                });
                if !has_unstable && self.parts.cache.persistence() == CachePersistence::Active {
                    push_kept_entry(slot, &report, Vec::new(), entries);
                }
                merge_walk_unread(&mut report, &slot.listed.walk_unread);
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
                Ok(mut executed) => {
                    if executed.eligibility == PublishEligibility::Publishable
                        && self.parts.cache.persistence() == CachePersistence::Active
                    {
                        push_kept_entry(slot, &executed.report, executed.observed_entries, entries);
                    }
                    merge_walk_unread(&mut executed.report, &slot.listed.walk_unread);
                    results.push(SlotAnswer {
                        slot: slot.listed.slot,
                        answer: Ok(executed.report),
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

    /// Resolves cached admissions and invokes `LoadOutboundPort::load` once for all missing slots.
    fn load_pending_groups(
        &self,
        pending: &[AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>],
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
        let groups = self.groups.partition_compatible_groups(&slot_hosted);
        let linked_languages: Vec<LinkedLanguage> = prepared_languages
            .iter()
            .map(|lang| lang.linked.clone())
            .collect();
        let lang_seeds = language_seeds_from(prepared_languages);
        let mut loaded_per_pending: Vec<Option<LoadedGroupState>> =
            core::iter::repeat_with(|| None)
                .take(pending.len())
                .collect();
        let mut missing_indices = Vec::new();
        for (pending_idx, slot) in pending.iter().enumerate() {
            if slot.specs.is_empty() {
                continue;
            }
            let key = group_admission_key_from_rules(&slot.rule_seeds, &slot.hosted, &lang_seeds);
            if let Some(cached) = session_cache_get(&self.session, key) {
                if let Some(cell) = loaded_per_pending.get_mut(pending_idx) {
                    *cell = Some(LoadedGroupState {
                        programs: cached.programs,
                        requirements: cached.requirements,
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
        let mut load_refusals = BTreeMap::new();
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
                        let requirements =
                            Arc::new(ScreenRequirements::for_programs(&loaded.programs));
                        session_cache_put(
                            &self.session,
                            admission.cache_key,
                            loaded.programs.clone(),
                            Arc::clone(&requirements),
                        );
                        if let Some(cell) = loaded_per_pending.get_mut(pending_idx) {
                            *cell = Some(LoadedGroupState {
                                programs: loaded.programs,
                                requirements,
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

    /// Invokes `LoadOutboundPort::load` once with all missing slots in first-occurrence order.
    fn load_missing_slots(
        &self,
        pending: &[AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>],
        ordered_missing: &[PendingAdmission],
        linked_languages: &[LinkedLanguage],
    ) -> Vec<ryo_programs::LoadedRules> {
        let owned_groups: Vec<OwnedRuleGroup<'_>> = ordered_missing
            .iter()
            .filter_map(|admission| pending.get(usize::from(admission.pending_index)))
            .map(|slot| OwnedRuleGroup {
                packs: build_rule_packs(&slot.specs, &slot.observations),
                hosted: slot.hosted.as_slice(),
            })
            .collect();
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

    /// Maps a load-time [`ryo_programs::RefusedRule`] to its [`PipelineError`].
    fn map_rule_refusal(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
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

    /// Routes admitted files into balanced worker shards and records `QueryPoint::Route`.
    fn route_slot_shards(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
        selected_per_rule: &[SelectedRuleFiles],
        programs: &Programs,
        scan_bindings: &[ScanBinding],
        rule_requests: &[RequestPlace],
    ) -> crate::domain::route::concepts::engine_plan::types::RoutedShards {
        let route_start = self
            .parts
            .instruments
            .enter(PointName::from(QueryPoint::Route));
        let lengths: Vec<RouteFileLength> = slot
            .files
            .iter()
            .map(|file| {
                let len = match &file.source {
                    HeldSource::Resident(buf) => {
                        ByteLength::from(u64::try_from(buf.0.len()).unwrap_or(u64::MAX))
                    }
                    HeldSource::OnDisk { length, .. } => *length,
                    HeldSource::Unavailable => ByteLength::from(0_u64),
                };
                RouteFileLength(len)
            })
            .collect();
        let routed = self.shard_planner.build_routed_shards_with_keeping(
            &lengths,
            &slot.specs,
            selected_per_rule,
            programs,
            scan_bindings,
            &RoutingPolicy {
                shard_budget: ShardBudget::from(MAX_SCAN_SHARDS),
                rows: self.row_keeping,
                rule_requests,
            },
        );
        self.parts.instruments.leave(
            route_start,
            &[
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsIn),
                    value: CountAmount::from(u64::try_from(slot.files.len()).unwrap_or(u64::MAX)),
                },
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsOut),
                    value: CountAmount::from(
                        u64::try_from(routed.shards.len()).unwrap_or(u64::MAX),
                    ),
                },
            ],
        );
        routed
    }

    /// Prepares per-file project tables and builds the slot execution plan.
    fn plan_slot_with_population<'a>(
        &self,
        slot: &'a AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        physical_project: &PhysicalProject<'a, E::Corpus>,
        project_authority: ProjectAuthority<'_>,
        root_check: ProjectRoot,
    ) -> PlannedSlot<E> {
        let rule_count = slot.specs.len();
        let slice_candidates = slice_candidate_ordinals(Count::from(rule_count), &loaded.programs);
        let population = self.parts.cross_file.project_population(
            &loaded.programs,
            slice_candidates.as_slice(),
            ProjectInputs {
                root: &slot.listed.root,
                authority: project_authority,
                root_check,
                inventory: slot.listed.paths.as_ref(),
                observe: physical_project,
                scope: &slot.listed.request.project_search_scope,
                given_inventory: &slot.listed.request.given_project_inventory,
            },
        );
        let project_reach: Vec<ProjectReach> = (0_usize..rule_count)
            .map(|idx| {
                population.per_file(RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            })
            .collect();
        let plan = build_slot_plan_with_keeping(
            slot.listed.paths.as_ref(),
            slot.listed.request.hosted.clone(),
            Count::from(rule_count),
            &loaded.programs,
            &project_reach,
            self.row_keeping,
        );
        PlannedSlot { population, plan }
    }

    /// Executes steps 4 through 7 for one admitted slot with resident `Programs`.
    fn execute_single_slot(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        connections: &[LanguageConnection<E::Instruments>],
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
    ) -> Result<ExecutedSlotReport, PipelineError> {
        let (rules, files) = (Count::from(slot.specs.len()), Count::from(slot.files.len()));
        bump_slot_counters(counters, rules, files);
        let selected_per_rule = self.select_rule_files(slot);
        let observation_log = DiskObservationLog::default();
        let overlay_path_set: BTreeSet<FilePath> = slot.listed.overlays.keys().cloned().collect();
        let overlay_project = OverlayProject {
            overlay_paths: &overlay_path_set,
            given_inventory: &slot.listed.request.given_project_inventory,
            corpus: &self.parts.corpus,
            search_scope: &slot.listed.request.project_search_scope,
            disk_access: slot.listed.disk_access,
            observations: &observation_log,
        };
        let empty_digests = BTreeMap::new();
        let mut physical_project = PhysicalProject {
            corpus: &self.parts.corpus,
            search_scope: &slot.listed.request.project_search_scope,
            observations: &observation_log,
            slot_files: &slot.files,
            disk_access: slot.listed.disk_access,
            scanned_digests: &empty_digests,
        };
        let project_authority = resolve_project_authority(&slot.listed);
        let root_check = self.resolve_root_check(&slot.listed);
        let PlannedSlot { population, plan } = self.plan_slot_with_population(
            slot,
            loaded,
            &physical_project,
            project_authority,
            root_check.clone(),
        );
        let GroupedCrossFileRequests {
            rule_requests,
            groups: cf_groups,
        } = group_cross_file_requests(&plan.closed_rules, &selected_per_rule, rules);
        let file_languages =
            classify_slot_languages(&slot.files, slot.source_language, connections);
        let mut shard_outputs = {
            let routed = self.route_slot_shards(
                slot,
                &selected_per_rule,
                &loaded.programs,
                plan.scan_bindings.as_slice(),
                &rule_requests,
            );
            let closed_project_needs =
                compute_closed_project_needs(&plan.closed_rules, &loaded.programs, connections);
            let project_tables = [population];
            let scan_ctx = ScanRunContext {
                slot,
                loaded,
                plan: &plan,
                connections,
                prepared_languages,
                file_languages: &file_languages,
                selections: &routed.selections,
                selection_per_file: &routed.selection_per_file,
                overlay_project: &overlay_project,
                project_tables: &project_tables,
                closed_project_needs: &closed_project_needs,
            };
            self.run_scan_shards(&scan_ctx, routed.shards, counters)?
        };
        let closed_answers_list = if cf_groups.is_empty() {
            drop(shard_outputs.handovers);
            Vec::new()
        } else {
            physical_project.scanned_digests = &shard_outputs.file_digests;
            let cf_ctx = CrossFileContext {
                slot,
                programs: &loaded.programs,
                plan: &plan,
                sorted_paths: slot.listed.paths.as_ref(),
                physical_project: &physical_project,
                project_authority,
                root_check,
                cf_groups: &cf_groups,
                read_failures: &shard_outputs.read_failures,
            };
            self.run_cross_file_phase(&cf_ctx, shard_outputs.handovers)?
        };
        shard_outputs.file_digests.clear();
        merge_disk_read_failures(&observation_log, &mut shard_outputs.read_failures);
        self.decode_and_finalize_slot(
            slot,
            &loaded.programs,
            &ExecutedSlotOutputs {
                file_outcomes: &shard_outputs.file_outcomes,
                closed_answers: &closed_answers_list,
                worker_failures: &shard_outputs.read_failures,
            },
            &file_languages,
            &observation_log,
        )
    }

    /// Decodes per-file and cross-file outcomes into a [`QueryReport`] and computes cache
    /// publication eligibility from read stability and disk observation completeness.
    fn decode_and_finalize_slot(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
        loaded_programs: &Programs,
        outputs: &ExecutedSlotOutputs<'_, <E::Scan as ScanWorkers>::Store>,
        file_languages: &[FileLanguage],
        observation_log: &DiskObservationLog,
    ) -> Result<ExecutedSlotReport, PipelineError> {
        let decode_start = self
            .parts
            .instruments
            .enter(PointName::from(QueryPoint::Decode));
        let decoded = match self.slot_decoder.decode_slot_answers(
            slot.listed.paths.as_ref(),
            &slot.specs,
            loaded_programs,
            outputs.file_outcomes,
            outputs.closed_answers,
        ) {
            Ok(ans) => ans,
            Err(refusal) => {
                self.parts.instruments.leave(decode_start, &[]);
                return Err(PipelineError::Execution {
                    reason: Message::from(refusal.0),
                });
            }
        };
        let unread = self.collect_slot_unread(
            slot,
            loaded_programs,
            file_languages,
            outputs.worker_failures,
        );
        let report = QueryReport {
            rows: decoded.rows,
            unread,
            unknowns: decoded.unknowns,
            skipped: decoded.skipped,
        };
        self.parts.instruments.leave(
            decode_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(report.rows.len()).unwrap_or(u64::MAX)),
            }],
        );
        let finished_obs = finish_disk_observations(observation_log);
        let has_worker_divergence = !outputs.worker_failures.is_empty();
        let has_unstable_read = slot.files.iter().any(|held| {
            held.failure
                .as_ref()
                .is_some_and(|failure| failure.kind == ReadFailureKind::Unstable)
        }) || outputs
            .worker_failures
            .values()
            .any(|failure| failure.kind == ReadFailureKind::Unstable)
            || has_worker_divergence;
        let eligibility = if has_unstable_read
            || finished_obs.completeness == ObservationCompleteness::UnrecordableSeen
        {
            PublishEligibility::SkipPublish
        } else {
            PublishEligibility::Publishable
        };
        Ok(ExecutedSlotReport {
            report,
            observed_entries: finished_obs.entries,
            eligibility,
        })
    }

    /// Collects sorted, deduplicated [`Unread`] records for `slot`, reporting unclaimed non-code
    /// files only under [`UnclaimedPolicy::Report`] when at least one rule reads a language or
    /// project relation.
    fn collect_slot_unread(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
        loaded_programs: &Programs,
        file_languages: &[FileLanguage],
        worker_failures: &BTreeMap<FileIndex, HeldReadFailure>,
    ) -> Vec<Unread> {
        let connections = self.parts.language.connections();
        let needs_language = self.unclaimed_policy == UnclaimedPolicy::Report
            && (0_usize..slot.specs.len()).any(|rule_idx| {
                let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));
                program_bases(loaded_programs, ordinal).iter().any(|base| {
                    match CatalogService.relation_named(NameRef::from(base.name.as_ref())) {
                        RelationLookup::Found(relation) => matches!(
                            DescriptionService.provenance_of(relation),
                            Provenance::Trees | Provenance::Manifests
                        ),
                        RelationLookup::NotARelation => connections.iter().any(|connection| {
                            connection
                                .walk()
                                .named_declarations()
                                .iter()
                                .any(|decl| <&str>::from(decl.name) == base.name.as_ref())
                        }),
                    }
                })
            });
        let mut unread: Vec<Unread> = slot
            .files
            .iter()
            .enumerate()
            .zip(file_languages.iter())
            .filter_map(|((file_idx, held), file_lang)| {
                let effective_failure = held
                    .failure
                    .as_ref()
                    .or_else(|| worker_failures.get(&FileIndex::from(file_idx)));
                if let Some(failure) = effective_failure {
                    Some(Unread {
                        path: held.path.clone(),
                        reason: ReadFailure::from(failure.reason.clone()),
                    })
                } else if needs_language
                    && slot.listed.request.source_language == SourceLanguage::Recognized
                    && *file_lang == FileLanguage::Unclaimed
                    && self.parts.language.reads_manifest(&held.path) != ManifestReading::Read
                    && !connections.iter().any(|connection| {
                        connection
                            .project()
                            .primary_role(SourcePath::from(held.path.as_ref()))
                            == PrimaryFileRole::Configuration
                    })
                {
                    Some(Unread {
                        path: held.path.clone(),
                        reason: ReadFailure::from(UNCLAIMED_LANGUAGE_REASON.to_owned()),
                    })
                } else {
                    None
                }
            })
            .collect();
        unread.sort_by(|left, right| left.path.cmp(&right.path));
        unread.dedup();
        unread
    }

    /// Evaluates compiled request and rule globs against the slot's canonical [`SortedPaths`].
    fn select_rule_files(
        &self,
        slot: &AdmittedSlot<<E::PathGlobs as PathGlobsOutboundPort>::Compiled>,
    ) -> Vec<SelectedRuleFiles> {
        let mut selected_per_rule = Vec::with_capacity(slot.specs.len());
        let mut tmp_selected: Vec<GlobPathOrdinal> = Vec::new();
        for rule_glob in &slot.rule_globs {
            let includes = [&slot.request_globs, &rule_glob.include];
            self.parts.path_globs.select(
                &slot.listed.paths,
                &includes,
                &rule_glob.exclude,
                &mut tmp_selected,
            );
            let mut files = BTreeSet::new();
            for num in &tmp_selected {
                if let Ok(idx) = usize::try_from(u32::from(*num)) {
                    let _inserted = files.insert(FileIndex::from(idx));
                }
            }
            selected_per_rule.push(SelectedRuleFiles { files });
        }
        selected_per_rule
    }

    /// Resolves [`ProjectRoot`] check state for disk versus in-memory requests.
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

    /// Shares immutable scan inputs, fans shards across `SchedulerOutboundPort::spread`, and collects
    /// ordered file outcomes and worker handovers.
    fn run_scan_shards(
        &self,
        ctx: &ScanRunContext<'_, E>,
        shards: Vec<Shard>,
        counters: &mut BatchCounters,
    ) -> Result<ScanShardOutputs<<E::CrossFile as CrossFile>::Store, E::Instruments>, PipelineError>
    {
        let screen_langs = build_screen_languages(ctx.connections, ctx.prepared_languages);
        let scan_languages: Vec<ScanLanguage<'_, E::Instruments>> = ctx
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
        let notes_req = if ctx.closed_project_needs.notes_languages.is_empty()
            && ctx.closed_project_needs.manifest_languages.is_empty()
        {
            NotesRequirement::Unwanted
        } else {
            NotesRequirement::Wanted
        };
        let owned_targets = build_scan_targets(
            ctx.file_languages,
            ctx.selection_per_file,
            ctx.selections,
            notes_req,
        );
        let targets: Vec<ryo_engine::ScanTarget<'_>> = owned_targets
            .iter()
            .map(|target| ryo_engine::ScanTarget {
                language: target.language,
                bindings: target.bindings.as_slice(),
            })
            .collect();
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
        let shard_limit = JobCount::from(u32::try_from(shards.len()).unwrap_or(u32::MAX));
        let transfer_vocab: Vec<TransferVocabulary<'_>> = ctx
            .connections
            .iter()
            .enumerate()
            .map(|(idx, conn)| TransferVocabulary {
                language: LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                reasons: conn.walk().unknown_reasons(),
            })
            .collect();
        let shard_queue = Mutex::new(VecDeque::from(shards));
        let giant_gate = GiantFileGate::new(Count::from(MAX_CONCURRENT_GIANT_FILES));
        let spread_result = self
            .parts
            .scheduler
            .spread_workers(shard_limit, |_worker_num, active_workers| {
                let worker_share = WorkerShare(Count::from(
                    usize::try_from(u32::from(active_workers))
                        .unwrap_or(1_usize)
                        .max(1_usize),
                ));
                self.execute_worker_batch(
                    ctx,
                    &shared,
                    worker_share,
                    &transfer_vocab,
                    &shard_queue,
                    &giant_gate,
                )
            })
            .map_err(|err| PipelineError::Execution {
                reason: Message::from(err.to_string()),
            })?;
        merge_worker_batch_outputs(spread_result.values, counters)
    }

    /// Executes one worker's stolen shard sequence reusing a single `ScanScratch` and `Handover`,
    /// then seals the handover via `CrossFile::receive`.
    fn execute_worker_batch(
        &self,
        ctx: &ScanRunContext<'_, E>,
        shared: &<E::Scan as ScanWorkers>::Shared<'_>,
        worker_share: WorkerShare,
        transfer_vocab: &[TransferVocabulary<'_>],
        shard_queue: &Mutex<VecDeque<Shard>>,
        giant_gate: &GiantFileGate,
    ) -> ShardWorkerResult<<E::CrossFile as CrossFile>::Store, E::Instruments> {
        let mut scratch = self.parts.scan.open(
            shared,
            worker_share,
            JobRules(ctx.plan.all_places.as_slice()),
        );
        let open_counters = scratch.open_counters();
        let mut state = WorkerBatchState {
            scan_failure: None,
            file_answers: FileAnswers::default(),
            handover: self.parts.cross_file.handover(
                program_symbols(&ctx.loaded.programs),
                AbsentWord::Known(absent_word(&ctx.loaded.programs)),
                transfer_vocab,
            ),
            counters: ScanCounters::default(),
            reads: Count::from(0_usize),
            read_failures: Vec::new(),
            file_digests: Vec::new(),
        };
        let mut per_file_outcomes = Vec::new();
        loop {
            let next_shard = shard_queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            let Some(batch_shard) = next_shard else {
                break;
            };
            let job_start = self
                .parts
                .instruments
                .enter(PointName::from(QueryPoint::Job));
            let mut shard_files = 0_usize;
            for file_index in batch_shard.files {
                shard_files = shard_files.saturating_add(usize::from(self.scan_shard_entry(
                    ctx,
                    file_index,
                    giant_gate,
                    &mut scratch,
                    &mut state,
                    &mut per_file_outcomes,
                )));
            }
            self.parts.instruments.leave(
                job_start,
                &[MeasurementCount {
                    name: CountName::from(QueryCount::RowsIn),
                    value: CountAmount::from(u64::try_from(shard_files).unwrap_or(u64::MAX)),
                }],
            );
        }
        self.drain_deferred_giants(
            ctx,
            giant_gate,
            &mut scratch,
            &mut state,
            &mut per_file_outcomes,
        );
        scratch.close();
        self.parts.cross_file.receive(&mut state.handover);
        ShardWorkerResult {
            scan_failure: state.scan_failure,
            file_outcomes: per_file_outcomes,
            handover: state.handover,
            counters: state.counters,
            open_counters,
            reads: state.reads,
            read_failures: state.read_failures,
            file_digests: state.file_digests,
        }
    }

    /// Scans one shard entry under giant-file admission bounding and opportunistically drains a
    /// deferred giant file when a permit is free.
    fn scan_shard_entry<'s>(
        &'s self,
        ctx: &ScanRunContext<'_, E>,
        file_index: FileIndex,
        giant_gate: &GiantFileGate,
        scratch: &mut <E::Scan as ScanWorkers>::Scratch<'s>,
        state: &mut WorkerBatchState<<E::CrossFile as CrossFile>::Store, E::Instruments>,
        per_file_outcomes: &mut Vec<FileOutcomes<<E::CrossFile as CrossFile>::Store>>,
    ) -> Count {
        let is_giant = ctx
            .slot
            .files
            .get(usize::from(file_index))
            .is_some_and(|held| held_file_byte_length(held).0 >= GIANT_FILE_BYTES);
        if is_giant {
            let Some(permit) = giant_gate.try_enter() else {
                giant_gate.defer(file_index);
                return Count::from(0_usize);
            };
            let scanned =
                self.scan_and_collect_file(ctx, file_index, scratch, state, per_file_outcomes);
            drop(permit);
            return scanned;
        }
        let mut scanned = usize::from(self.scan_and_collect_file(
            ctx,
            file_index,
            scratch,
            state,
            per_file_outcomes,
        ));
        if let Some(admitted) = giant_gate.try_take_deferred() {
            scanned = scanned.saturating_add(usize::from(self.scan_and_collect_file(
                ctx,
                admitted.file_index,
                scratch,
                state,
                per_file_outcomes,
            )));
            drop(admitted.permit);
        }
        Count::from(scanned)
    }

    /// Drains any remaining deferred giant files under bounded concurrency once all shards are claimed.
    fn drain_deferred_giants<'s>(
        &'s self,
        ctx: &ScanRunContext<'_, E>,
        giant_gate: &GiantFileGate,
        scratch: &mut <E::Scan as ScanWorkers>::Scratch<'s>,
        state: &mut WorkerBatchState<<E::CrossFile as CrossFile>::Store, E::Instruments>,
        per_file_outcomes: &mut Vec<FileOutcomes<<E::CrossFile as CrossFile>::Store>>,
    ) {
        while let Some(admitted) = giant_gate.wait_take_deferred() {
            let job_start = self
                .parts
                .instruments
                .enter(PointName::from(QueryPoint::Job));
            let drained = usize::from(self.scan_and_collect_file(
                ctx,
                admitted.file_index,
                scratch,
                state,
                per_file_outcomes,
            ));
            drop(admitted.permit);
            self.parts.instruments.leave(
                job_start,
                &[MeasurementCount {
                    name: CountName::from(QueryCount::RowsIn),
                    value: CountAmount::from(u64::try_from(drained).unwrap_or(u64::MAX)),
                }],
            );
        }
    }

    /// Scans one file and records any non-empty outcomes, returning `Count(1)` when the file existed.
    fn scan_and_collect_file<'s>(
        &'s self,
        ctx: &ScanRunContext<'_, E>,
        file_index: FileIndex,
        scratch: &mut <E::Scan as ScanWorkers>::Scratch<'s>,
        state: &mut WorkerBatchState<<E::CrossFile as CrossFile>::Store, E::Instruments>,
        per_file_outcomes: &mut Vec<FileOutcomes<<E::CrossFile as CrossFile>::Store>>,
    ) -> Count {
        if let Some(outcome) = self.scan_shard_file(ctx, file_index, scratch, state) {
            if !outcome.outcomes.is_empty() {
                per_file_outcomes.push(outcome);
            }
            Count::from(1_usize)
        } else {
            Count::from(0_usize)
        }
    }

    /// Scans one routed file inside an open worker batch and appends its counters.
    fn scan_shard_file<'s>(
        &'s self,
        ctx: &ScanRunContext<'_, E>,
        file_index: FileIndex,
        scratch: &mut <E::Scan as ScanWorkers>::Scratch<'s>,
        state: &mut WorkerBatchState<<E::CrossFile as CrossFile>::Store, E::Instruments>,
    ) -> Option<FileOutcomes<<E::CrossFile as CrossFile>::Store>> {
        let file_idx = usize::from(file_index);
        let held = ctx.slot.files.get(file_idx)?;
        let source_path = SourcePath::from(held.path.as_ref());
        let file_lang = ctx
            .file_languages
            .get(file_idx)
            .copied()
            .unwrap_or(FileLanguage::Unclaimed);
        let selection = ctx
            .selection_per_file
            .get(file_idx)
            .copied()
            .unwrap_or_else(|| SelectionNumber::from(0_u32));
        let enabled = ctx
            .selections
            .get(usize::try_from(u32::from(selection)).unwrap_or(usize::MAX))
            .map_or(&[][..], Vec::as_slice);
        let project_notes = project_notes_for_file(
            file_lang,
            &held.path,
            ctx.closed_project_needs,
            ctx.connections,
        );
        let record_digest = if ctx.plan.closed_rules.is_empty() {
            DigestRecording::Skip
        } else {
            DigestRecording::Record
        };
        let on_disk_result = self.read_shard_file_on_disk(held, file_index, record_digest, state);
        let (file_read, effective_exec) = match &on_disk_result {
            OnDiskReadOutcome::Read(version) => {
                let exec = to_engine_executable(version.stamp.executable);
                (
                    FileRead::Available {
                        bytes: EngineFileBytes::from(version.bytes.as_ref()),
                        executable: exec,
                    },
                    exec,
                )
            }
            OnDiskReadOutcome::Failed(failure) => (failure_to_file_read(failure), held.executable),
            OnDiskReadOutcome::NotNeeded => (held_file_read(held), held.executable),
        };
        let scan_file = ScanFile {
            file: FileId::from(u32::try_from(file_idx).unwrap_or(u32::MAX)),
            path: source_path,
            language: file_lang,
            read: file_read,
            rules: EnabledRules {
                selection,
                rules: enabled,
            },
            naming: match ctx.slot.listed.request.source_language {
                SourceLanguage::Recognized => LanguageNaming::Detected,
                SourceLanguage::Named(_) => LanguageNaming::Named,
            },
            observe: ctx.overlay_project,
            project_tables: ctx.project_tables,
            project: project_notes,
            executable: Ok(effective_exec),
            root: &ctx.slot.listed.root,
        };
        state.file_answers.clear();
        let mut file_handover = state.handover.file();
        let scan_res = self.parts.scan.scan(
            scan_file,
            scratch,
            &mut state.file_answers,
            &mut file_handover,
        );
        drop(file_handover);
        if let OnDiskReadOutcome::Failed(failure) = on_disk_result {
            state.read_failures.push(WorkerReadFailure {
                file_index,
                failure,
            });
        }
        Some(state.finish_scan(file_index, &held.path, scan_res))
    }

    /// Reads one deferred on-disk file when a worker visits it, counting and timing the read,
    /// verifying its post-read stamp against admission uniformly across cache modes, and computing
    /// its content digest in parallel when cross-file rules require lazy-read verification.
    fn read_shard_file_on_disk(
        &self,
        held: &HeldFile,
        file_index: FileIndex,
        record_digest: DigestRecording,
        state: &mut WorkerBatchState<<E::CrossFile as CrossFile>::Store, E::Instruments>,
    ) -> OnDiskReadOutcome {
        match (&held.source, &held.failure) {
            (HeldSource::OnDisk { entry, .. }, None) => {
                let read_start = self
                    .parts
                    .instruments
                    .enter(PointName::from(QueryPoint::Read));
                let read_res = self.parts.corpus.read(CorpusEntry::from(entry));
                self.parts.instruments.leave(read_start, &[]);
                state.reads = Count::from(usize::from(state.reads).saturating_add(1_usize));
                match read_res {
                    Ok(version) => match stamp_matches(entry, &version.stamp) {
                        StampMatch::Matched => {
                            if record_digest == DigestRecording::Record {
                                let content = digest_bytes(EncodedSlice(version.bytes.as_ref()));
                                state.file_digests.push(WorkerFileDigest {
                                    file_index,
                                    content,
                                });
                            }
                            OnDiskReadOutcome::Read(version)
                        }
                        StampMatch::Changed => OnDiskReadOutcome::Failed(HeldReadFailure {
                            kind: ReadFailureKind::Unstable,
                            reason: InputReadFailure::from(
                                CHANGED_WHILE_READING_MESSAGE.to_owned(),
                            ),
                        }),
                    },
                    Err(err) => OnDiskReadOutcome::Failed(corpus_error_to_held_failure(err)),
                }
            }
            _ => OnDiskReadOutcome::NotNeeded,
        }
    }

    /// Evaluates cross-file rules across all worker handovers.
    fn run_cross_file_phase(
        &self,
        ctx: &CrossFileContext<'_, E>,
        handovers: Vec<Handover<<E::CrossFile as CrossFile>::Store, E::Instruments>>,
    ) -> Result<Vec<CrossFileAnswer<<E::CrossFile as CrossFile>::Store>>, PipelineError> {
        let cf_start = self
            .parts
            .instruments
            .enter(PointName::from(QueryPoint::CrossFile));
        let req_files = build_request_files(&ctx.slot.files, ctx.read_failures);
        let group_file_vecs: Vec<Vec<RequestFile<'_>>> = ctx
            .cf_groups
            .iter()
            .map(|group| {
                group
                    .files
                    .iter()
                    .filter_map(|&idx| req_files.get(usize::from(idx)).cloned())
                    .collect()
            })
            .collect();
        let cf_requests: Vec<CrossFileRequest<'_, _, _>> = ctx
            .cf_groups
            .iter()
            .zip(group_file_vecs.iter())
            .map(|(group, files_vec)| CrossFileRequest {
                inputs: ProjectInputs {
                    root: &ctx.slot.listed.root,
                    authority: ctx.project_authority,
                    root_check: ctx.root_check.clone(),
                    inventory: ctx.sorted_paths,
                    observe: ctx.physical_project,
                    scope: &ctx.slot.listed.request.project_search_scope,
                    given_inventory: &ctx.slot.listed.request.given_project_inventory,
                },
                rules: group.rules.as_slice(),
                programs: ctx.programs,
                request: group.place,
                inventory_files: req_files.as_slice(),
                files: files_vec.as_slice(),
                hosted: &ctx.plan.hosts,
            })
            .collect();
        let total_rules: usize = ctx.cf_groups.iter().map(|group| group.rules.len()).sum();
        let mut retained_populations = ClosedPopulations::new();
        let cf_res = self.parts.cross_file.cross_file(
            CrossFileRun {
                requests: cf_requests.as_slice(),
                bindings: ctx.plan.scan_bindings.as_slice(),
                registered_work: Count::from(total_rules),
            },
            Handovers(handovers),
            &mut retained_populations,
        );
        self.parts.instruments.leave(cf_start, &[]);
        match cf_res {
            Ok(cf_answers) => Ok(cf_answers.rules),
            Err(CrossFileError::MemoryRead(message)) => Err(PipelineError::Io {
                what: Port::Corpus,
                reason: ReadFailure::from(String::from(message)),
            }),
            Err(CrossFileError::WorkersFailed) => Err(PipelineError::Execution {
                reason: Message::from(CROSS_FILE_FAILED_MESSAGE),
            }),
        }
    }
}

/// Outcome of attempting an on-demand worker read for a deferred disk source.
enum OnDiskReadOutcome {
    /// Source was already resident or failed during admission.
    NotNeeded,
    /// Deferred disk source was read and verified at scan time.
    Read(FileVersion),
    /// Deferred disk source failed or became unstable at scan time.
    Failed(HeldReadFailure),
}

/// Merges per-worker scan batch results into sorted file outcomes, handovers, and batch counters.
fn merge_worker_batch_outputs<S, I>(
    mut worker_results: Vec<ShardWorkerResult<S, I>>,
    counters: &mut BatchCounters,
) -> Result<ScanShardOutputs<S, I>, PipelineError>
where
    S: ryo_table::Tables,
{
    if let Some(first) = worker_results.first() {
        counters.requirement_programs = Count::from(
            usize::from(counters.requirement_programs)
                .saturating_add(usize::from(first.open_counters.requirement_programs)),
        );
        counters.requirement_bindings = Count::from(
            usize::from(counters.requirement_bindings)
                .saturating_add(usize::from(first.open_counters.requirement_bindings)),
        );
        counters.bound_proofs = Count::from(
            usize::from(counters.bound_proofs)
                .saturating_add(usize::from(first.open_counters.bound_proofs)),
        );
    }
    let failure = worker_results
        .iter_mut()
        .filter_map(|worker| worker.scan_failure.take())
        .min_by_key(|failure| failure.file_index);
    let mut all_file_outcomes = Vec::new();
    let mut handovers = Vec::with_capacity(worker_results.len());
    let mut read_failures = BTreeMap::new();
    let mut file_digests = BTreeMap::new();
    for worker_res in worker_results {
        merge_scan_counters(counters, worker_res.counters);
        counters.reads =
            Count::from(usize::from(counters.reads).saturating_add(usize::from(worker_res.reads)));
        if failure.is_some() {
            // Account for every worker, but never publish a failed slot's partial answers.
            continue;
        }
        for item in worker_res.read_failures {
            let _prev = read_failures.insert(item.file_index, item.failure);
        }
        for digest in worker_res.file_digests {
            let _prev = file_digests.insert(digest.file_index, digest.content);
        }
        all_file_outcomes.extend(worker_res.file_outcomes);
        handovers.push(worker_res.handover);
    }
    if let Some(failure) = failure {
        return Err(PipelineError::Execution {
            reason: failure.reason,
        });
    }
    all_file_outcomes.sort_by_key(|entry| entry.file_index);
    Ok(ScanShardOutputs {
        file_outcomes: all_file_outcomes,
        handovers,
        read_failures,
        file_digests,
    })
}

/// Groups cross-file `closed_rules` by their sorted selected file-index set, assigning each
/// distinct non-empty file set a deterministic [`RequestPlace`].
fn group_cross_file_requests(
    closed_rules: &[ryo_engine::ClosedRule],
    selected_per_rule: &[SelectedRuleFiles],
    rule_count: Count,
) -> GroupedCrossFileRequests {
    let mut rule_requests = vec![RequestPlace::from(0_u32); usize::from(rule_count)];
    let mut cf_group_map: BTreeMap<CrossFileFileSet, usize> = BTreeMap::new();
    let mut cf_groups: Vec<CrossFileGroup> = Vec::new();
    for closed in closed_rules {
        let rule_idx = usize::from(closed.binding.0);
        let mut indices: Vec<FileIndex> = selected_per_rule
            .get(rule_idx)
            .map(|sel| sel.files.iter().copied().collect())
            .unwrap_or_default();
        indices.sort_unstable();
        if indices.is_empty() {
            continue;
        }
        let key = CrossFileFileSet(indices);
        let group_idx = if let Some(&existing) = cf_group_map.get(&key) {
            existing
        } else {
            let next = cf_groups.len();
            let place = RequestPlace::from(u32::try_from(next).unwrap_or(u32::MAX));
            let _prev = cf_group_map.insert(key.clone(), next);
            cf_groups.push(CrossFileGroup {
                files: key.0,
                rules: Vec::new(),
                place,
            });
            next
        };
        if let Some(group) = cf_groups.get_mut(group_idx) {
            group.rules.push(*closed);
            if let Some(req_slot) = rule_requests.get_mut(rule_idx) {
                *req_slot = group.place;
            }
        }
    }
    GroupedCrossFileRequests {
        rule_requests,
        groups: cf_groups,
    }
}

/// Returns the known source byte length of a held file before on-disk reading.
#[must_use = "compare the file byte length against the giant-file admission threshold"]
fn held_file_byte_length(held: &HeldFile) -> ByteLength {
    match &held.source {
        HeldSource::OnDisk { length, .. } => *length,
        HeldSource::Resident(bytes) => {
            ByteLength::from(u64::try_from(bytes.0.len()).unwrap_or(u64::MAX))
        }
        HeldSource::Unavailable => ByteLength::from(0_u64),
    }
}

impl GiantFileGate {
    /// Creates a per-run giant-file admission gate allowing at most `limit.max(1)` concurrent
    /// workers to expand giant files at the same time.
    #[must_use = "share GiantFileGate across workers in run_scan_shards"]
    pub(super) fn new(limit: Count) -> Self {
        Self {
            limit: Count::from(usize::from(limit).max(1_usize)),
            deferred_count: AtomicUsize::new(0_usize),
            state: Mutex::new(GiantGateState::default()),
            ready: Condvar::new(),
        }
    }

    /// Non-blocking attempt to acquire a giant-file permit immediately.
    #[must_use = "hold the returned permit while scanning the giant file"]
    pub(super) fn try_enter(&self) -> Option<GiantFilePermit<'_>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let active = usize::from(state.active);
        (active < usize::from(self.limit)).then(|| {
            state.active = Count::from(active.saturating_add(1_usize));
            GiantFilePermit { gate: self }
        })
    }

    /// Defers a giant file to the shared queue while all permits are currently occupied.
    pub(super) fn defer(&self, file_index: FileIndex) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.deferred.push_back(file_index);
        let _prev = self.deferred_count.fetch_add(1_usize, Ordering::Release);
        self.ready.notify_one();
    }

    /// Opportunistically pops one deferred giant file and acquires a permit without blocking.
    #[must_use = "scan the returned deferred giant file while holding its permit"]
    pub(super) fn try_take_deferred(&self) -> Option<AdmittedGiantFile<'_>> {
        if self.deferred_count.load(Ordering::Acquire) == 0_usize {
            return None;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let active = usize::from(state.active);
        if active < usize::from(self.limit)
            && let Some(file_index) = state.deferred.pop_front()
        {
            let _prev = self.deferred_count.fetch_sub(1_usize, Ordering::AcqRel);
            state.active = Count::from(active.saturating_add(1_usize));
            if state.deferred.is_empty() {
                self.ready.notify_all();
            }
            return Some(AdmittedGiantFile {
                file_index,
                permit: GiantFilePermit { gate: self },
            });
        }
        None
    }

    /// Blocks until a permit is available to scan the next deferred giant file, or returns `None`
    /// once no deferred giant files remain.
    #[must_use = "scan the returned deferred giant file while holding its permit"]
    pub(super) fn wait_take_deferred(&self) -> Option<AdmittedGiantFile<'_>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if state.deferred.is_empty() {
                return None;
            }
            let active = usize::from(state.active);
            if active < usize::from(self.limit) {
                let file_index = state.deferred.pop_front()?;
                let _prev = self.deferred_count.fetch_sub(1_usize, Ordering::AcqRel);
                state.active = Count::from(active.saturating_add(1_usize));
                if state.deferred.is_empty() {
                    self.ready.notify_all();
                }
                return Some(AdmittedGiantFile {
                    file_index,
                    permit: GiantFilePermit { gate: self },
                });
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for GiantFilePermit<'_> {
    fn drop(&mut self) {
        let mut state = self
            .gate
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.active = Count::from(usize::from(state.active).saturating_sub(1_usize));
        self.gate.ready.notify_one();
    }
}
