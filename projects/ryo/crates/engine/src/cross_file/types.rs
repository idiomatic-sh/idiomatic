//! Public request, input, project authority, shard addressing, and answer types for `cross_file`.

use super::concepts::carry::types::{FileHandoverRecord, FinalizeState, PackedSuffix, WordSlot};
use super::concepts::framing::types::RequestIndex;
use super::concepts::joined::types::DispatchedRequest;
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::population::types::CachedPopulation;
use super::concepts::population::types::InventoryInputsDigest;
use super::concepts::population::types::{CollectedPopulation, ProjectPopulationSlot};
use ryo_relations::catalog::types::Relation;
use std::sync::Arc;

use crate::scan::types::AbsentWord;
use crate::scan::types::RowKeeping;
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_relations::terms::types::UnknownName;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

use crate::scan::types::{BindingPlace, PartialRead, RuleAnswer};

use crate::scan::types::{FileBytes, RequestPlace, ScanBinding};
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ProjectDependency;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::path::Path;

/// Closed vocabulary of cross-file measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CrossFilePoint {
    /// Per-file project population layout construction.
    ProjectPopulation,
    /// Per-rule budget check.
    BudgetCheck,
    /// Project population file and manifest preparation.
    PopulationFiles,
    /// Project population candidate entry gathering.
    PopulationEntries,
    /// Project population entry observation.
    PopulationObserve,
    /// Project population file numbering.
    PopulationNumbers,
    /// Project population provider reads.
    PopulationProvider,
    /// Collection of a validated provider batch into engine rows.
    PopulationCollect,
    /// Per-file project table reads during a file visit.
    PopulationFileTables,
    /// Shard handover suffix finalization.
    Receive,
    /// Full coordinator cross-file run.
    CrossFile,
    /// Joining worker handovers in file order.
    CarryJoin,
    /// Last-reader reference counting.
    LastReaderCount,
    /// Delivering joined inputs to a cross-file rule.
    JoinedInputs,
    /// Repeat evaluation memo checks.
    RepeatsPrior,
    /// Numbering a request's inventory in the joined world.
    JoinedNumber,
    /// Evaluating one cross-file program.
    EvaluateProgram,
    /// Binding a request's host tables.
    EvaluateBindHosted,
    /// Setting up a cross-file evaluation frame.
    EvaluateSetup,
    /// Per-node reuse memo hit.
    EvaluateMemoHit,
    /// Per-node reuse memo miss.
    EvaluateMemoMiss,
    /// Framing inputs and restricting uncertain partitions.
    EvaluateFrame,
    /// Publishing cross-file finding rows.
    EvaluatePublish,
    /// Locating cross-file answer rows.
    Locate,
    /// Releasing a carried table after its last reader.
    LastReaderRelease,
    /// Spreading cross-file shards.
    Spread,
    /// Executing one cross-file shard job.
    SpreadJob,
    /// Sharing the joined dictionary across shards.
    Share,
    /// Advancing a per-file locator to a new file.
    LocateNextFile,
}

/// Closed vocabulary of cross-file budget check outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrossFileOutcome {
    /// Rule fits within budget.
    Fits,
    /// Rule exceeds budget.
    Exceeds,
    /// Reading the underlying budget measurement failed.
    ReadError,
}

/// Zero-based interleaved shard ordinal passed to [`crate::spread::types::CrossFileJobs::run_shard`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShardOrdinal(u32);

impl From<u32> for ShardOrdinal {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ShardOrdinal> for u32 {
    #[inline]
    fn from(value: ShardOrdinal) -> Self {
        value.0
    }
}

/// Total number of interleaved shards executing a call's cross-file groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShardCount(u32);

impl From<u32> for ShardCount {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ShardCount> for u32 {
    #[inline]
    fn from(value: ShardCount) -> Self {
        value.0
    }
}

/// Every worker's finalized hand-over handed once to `CrossFileServicePort::cross_file`.
pub struct Handovers<S>(pub Vec<Handover<S>>)
where
    S: Tables;

/// Whether the repository base is host-supplied or rooted on a native filesystem path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProjectAuthority<'a> {
    /// The host supplies the project entries and inventory in memory.
    Given,
    /// The project reads from this native base directory.
    Disk(&'a Path),
}

/// Result of checking the project root before entering `cross_file`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProjectRoot {
    /// The project root is a usable directory.
    Usable,
    /// The project root is missing or not a directory; every project read refuses with this text.
    Refused(ToolMessage),
}

/// Whether a rule may read the project per file or only in the cross-file phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProjectReach {
    /// Each file's visit reads its slice via `ProjectTablesServicePort`.
    PerFile,
    /// The rule reads the project only in `CrossFileServicePort::cross_file`.
    WholeProject,
}

/// Repository inputs needed by both per-file and closed project reads.
pub struct ProjectInputs<'a> {
    /// Repository root path (`ProjectRequest.root`).
    pub root: &'a RootPath,
    /// Whether the project is host-supplied or disk-rooted.
    pub authority: ProjectAuthority<'a>,
    /// Caller's pre-checked root usability verdict.
    pub root_check: ProjectRoot,
    /// Sorted repository file inventory defining project file numbering.
    pub inventory: &'a [FilePath],
    /// Declared search scope and ordered roots.
    pub scope: &'a ProjectSearchScope,
    /// Host-supplied inventory overlay and completeness.
    pub given_inventory: &'a GivenProjectInventory,
}

/// One admitted cross-file rule and its row publication policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClosedRule {
    /// Canonical binding ordinal indexing `CrossFileRun.bindings`.
    pub binding: BindingPlace,
    /// Rule ordinal within the request's `Programs`.
    pub rule: RuleOrdinal,
    /// Controls duplicate typed finding rows.
    pub rows: RowKeeping,
}

/// Read outcome of one file in a cross-file request's listed or inventory slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestFile<'r> {
    /// File bytes were read successfully and held by the caller until the run ends.
    Read {
        /// Run-wide file identifier.
        file: FileId,
        /// Repository-relative path named by the request.
        path: SourcePath<'r>,
        /// Immutable bytes used to locate cross-file answer spans.
        bytes: FileBytes<'r>,
    },
    /// File bytes reside on disk and are loaded lazily only if an emitted finding needs span location.
    OnDisk {
        /// Run-wide file identifier.
        file: FileId,
        /// Repository-relative path named by the request.
        path: SourcePath<'r>,
    },
    /// File was listed but could not be read; its refusal reason is preserved verbatim.
    Unread {
        /// Run-wide file identifier.
        file: FileId,
        /// Path and host refusal reason.
        refused: Refused,
    },
    /// Listed file does not exist (`filesystem.file` omits its row and reports a partial).
    Absent {
        /// Run-wide file identifier.
        file: FileId,
        /// Repository-relative path named by the request.
        path: SourcePath<'r>,
    },
}

/// One request inside a call's cross-file run.
pub struct CrossFileRequest<'r, H, O> {
    /// Loaded programs resolving `ClosedRule::rule` ordinals.
    pub programs: &'r Programs,
    /// Original request position in the call.
    pub request: RequestPlace,
    /// Project inputs for closed collection, inventory numbering, and skipped paths.
    pub inputs: ProjectInputs<'r>,
    /// Admitted cross-file rules executed for this request.
    pub rules: &'r [ClosedRule],
    /// Independent read outcome for each full `inputs.inventory` slot.
    pub inventory_files: &'r [RequestFile<'r>],
    /// Request's listed subject files in path order.
    pub files: &'r [RequestFile<'r>],
    /// Host table suppliers indexed by `HostSource::supplier`.
    pub hosted: &'r [H],
    /// Live observation bridge for candidate entry states.
    pub observe: &'r O,
}

/// Complete cross-file coordinator run over every request in a call.
pub struct CrossFileRun<'r, H, O> {
    /// All requests participating in this call.
    pub requests: &'r [CrossFileRequest<'r, H, O>],
    /// Shared canonical binding registry indexed by `ClosedRule::binding`.
    pub bindings: &'r [ScanBinding],
    /// Total registered work before closed filtering (for cohort spread threshold checks).
    pub registered_work: Count,
}

/// Where a cross-file partial read occurred, addressed by path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartialPlace {
    /// Repository-wide partial read.
    Repository,
    /// One file path (which may be an inventory file outside the request's listed subjects).
    File(FilePath),
}

/// One partial input read attached to a cross-file rule answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CrossFilePartial {
    /// Repository or file location of the partial read.
    pub at: PartialPlace,
    /// Relation, cause, and missing scope in scan's vocabulary.
    pub read: PartialRead,
}

/// One cross-file rule's answer for one request.
pub struct CrossFileAnswer<S>
where
    S: Tables,
{
    /// Request answered.
    pub request: RequestPlace,
    /// Rule answered.
    pub rule: RuleOrdinal,
    /// Rule outcome in scan's shared `RuleAnswer<S>` vocabulary.
    pub answer: RuleAnswer<S>,
    /// Sorted syntax-rejected files (empty on an empty listed request).
    pub skipped: Box<[FilePath]>,
    /// Inputs read only in part.
    pub partial: Box<[CrossFilePartial]>,
}

/// Replay validation evidence collected for one original request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestDependencies {
    /// Original request whose answer depended on this evidence.
    pub request: RequestPlace,
    /// Consulted project dependencies including unlisted files and their fingerprints/absence.
    pub consulted: Vec<ProjectDependency>,
    /// Observed entry kinds independent of file contents.
    pub observed: Vec<EntryObservation>,
}

/// One request's unread/refused project files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestUnread {
    /// Request reporting these unread files.
    pub request: RequestPlace,
    /// Files refused by language project tools or unreadable during collection.
    pub files: Box<[Refused]>,
}

/// Complete output of `CrossFileServicePort::cross_file` for one call.
pub struct CrossFileAnswers<S>
where
    S: Tables,
{
    /// One answer per `(request, rule)` in original request/rule order.
    pub rules: Vec<CrossFileAnswer<S>>,
    /// Replay evidence from closed project collections keyed by original request.
    pub dependencies: Vec<RequestDependencies>,
    /// Each request's unread project files.
    pub unread: Box<[RequestUnread]>,
}

/// Per-coordinator workers sharing a single set of selected catalogs and instrumentation.
#[derive(Debug)]
pub struct CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers> {
    /// The shared store factory.
    pub stores: A,
    /// Handovers and transfers.
    pub carry: Transfer,
    /// Project input collection.
    pub project_collect: Collect,
    /// Request framing.
    pub framing: Frame,
    /// Per-shard evaluation.
    pub evaluate: Shard,
    /// Last-reader release.
    pub last_reader: Readers,
}

/// Edge-selected services retained together for the coordinator lifetime.
pub(super) struct CrossFileParts<W, P, D, Spread> {
    /// Worker policies.
    pub(super) workers: W,
    /// Project policy.
    pub(super) population: P,
    /// Coordinator words.
    pub(super) dictionaries: D,
    /// Scheduler.
    pub(super) spread: Spread,
}
/// One reader's declared unknown reasons in declaration order for seeding a worker handover.
#[derive(Clone, Copy, Debug)]
pub struct TransferVocabulary<'a> {
    /// Language index matching `FileLanguage::Claimed(language)` during scanning.
    pub language: LanguageNumber,
    /// Declared unknown reasons for `language`, in declaration order.
    pub reasons: &'a [UnknownName],
}

/// One worker's held hand-overs, packed blocks only (`S::Packed`), with suffix texts past prefix.
pub struct Handover<S>
where
    S: Tables,
{
    /// Frozen program prefix retained cheaply so coordinator join seeds the exact same words.
    pub(crate) prefix: FrozenDictionary,
    /// Transfer-world dictionary seeded from the frozen prefix plus reserved vocabularies.
    pub(crate) words: Dictionary,
    /// Exclusive end of the shared prefix (frozen dictionary + reserved vocabulary reasons).
    pub(crate) prefix_count: WordSlot,
    /// Destination reserved absent word identity.
    pub(crate) absent: AbsentWord,
    /// Reserved destination reason IDs per language in declaration order.
    pub(crate) reserved_reasons: FxHashMap<LanguageNumber, Vec<TextId>>,
    /// Distinct file paths interned on first encounter in this worker's transfer world.
    pub(crate) paths: Vec<FilePath>,
    /// Reverse lookup from path to worker-local file ordinal.
    pub(crate) path_ids: FxHashMap<FilePath, FileId>,
    /// Committed non-silent file records in worker visitation order.
    pub(crate) records: Vec<FileHandoverRecord<S>>,
    /// Per-file request completion witnesses recorded whenever `FileHandoverWriter::frontier` is called.
    pub(crate) dispatched_requests: Vec<DispatchedRequest>,
    /// Reserved vocabulary word spellings between `prefix.count()` and `prefix_count`, captured on finalization.
    pub(crate) reserved_prefix: PackedSuffix,
    /// Finalized suffix word spellings past `prefix_count`, populated by `receive`.
    pub(crate) finalized_suffix: PackedSuffix,
    /// Whether `receive` has finalized this shard's suffix.
    pub(crate) finalized: FinalizeState,
}

/// Retained closed project populations kept by the caller across calls and matched by full
/// authority, scope, inventory, and wanted relation set.
pub struct ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    /// Retained collection entries matched by [`ClosedPopulationKey`].
    pub(crate) entries: Vec<CachedPopulation<K>>,
}
/// Mutable accumulators populated while resolving coalesced closed-project populations.
pub(super) struct CollectedRequestSlots<P>
where
    P: Send + Sync + 'static,
{
    /// Deduplicated active closed populations indexed by [`ProjectPopulationSlot::Active`].
    pub(super) active_populations: Vec<Arc<CollectedPopulation<P>>>,
    /// Per-request population slot assignments.
    pub(super) pop_slots: Vec<ProjectPopulationSlot>,
    /// Per-request consulted/observed dependency metadata in original request order.
    pub(super) dependencies_by_req: Vec<Option<RequestDependencies>>,
    /// Per-request unread file lists in original request order.
    pub(super) unread_by_req: Vec<Option<RequestUnread>>,
}
/// Mutable coordinator context passed when resolving coalesced closed-project population groups.
pub(super) struct PopulationCollectContext<'a, S>
where
    S: Tables,
{
    /// Per-request sorted wanted relation lists.
    pub(super) per_req_wanted: &'a [Vec<Relation>],
    /// Coordinator-joined handovers supplying per-file notes and manifests.
    pub(super) joined: &'a JoinedHandovers<S>,
    /// Cross-run cache of retained closed project populations.
    pub(super) retained: &'a mut ClosedPopulations<S::Packed>,
    /// Output accumulators for the active cross-file run.
    pub(super) slots: CollectedRequestSlots<S::Packed>,
}

/// Group of requests sharing identical closed-project collection inputs whose wanted relations
/// can be coalesced into one closed collection pass.
pub(super) struct CoalescedCollectionGroup {
    /// Representative request index supplying the shared [`ProjectInputs`] and `inventory_files`.
    pub(super) representative: RequestIndex,
    /// Content digest of the representative request's inventory inputs.
    pub(super) inputs_digest: InventoryInputsDigest,
    /// Indices into `run.requests` belonging to this group.
    pub(super) members: Vec<RequestIndex>,
    /// Sorted deduplicated union of wanted project relations across [`Self::members`].
    pub(super) union_wanted: Vec<Relation>,
}
