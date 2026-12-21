//! Public request, input, project authority, shard addressing, and answer types for `cross_file`.

use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::{CarriedBlock, CarriedInput};
use ryo_language::author::types::Bytes;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_relations::catalog::types::Relation;
use ryo_relations::row_writer::types::Missing;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::answers::types::AbsentWord;
use crate::answers::types::RowKeeping;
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
    /// Optional measurement of one cross-file rule binding.
    EvaluateBinding,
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

/// Zero-based interleaved shard ordinal passed to `CrossFileJobs::run_shard`.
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
pub struct CrossFileAnswer<A> {
    /// Request answered.
    pub request: RequestPlace,
    /// Rule answered.
    pub rule: RuleOrdinal,
    /// Rule outcome in scan's shared `RuleAnswer<A>` vocabulary.
    pub answer: RuleAnswer<A>,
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
pub struct CrossFileAnswers<A> {
    /// One answer per `(request, rule)` in original request/rule order.
    pub rules: Vec<CrossFileAnswer<A>>,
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
/// One reader's declared unknown reasons in declaration order for seeding a worker handover.
#[derive(Clone, Copy, Debug)]
pub struct TransferVocabulary<'a> {
    /// Language index matching `FileLanguage::Claimed(language)` during scanning.
    pub language: LanguageNumber,
    /// Declared unknown reasons for `language`, in declaration order.
    pub reasons: &'a [UnknownName],
}

/// A word slot index in a worker's transfer-world dictionary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WordSlot(pub u64);

/// Whether a worker handover's suffix has been finalized by `CrossFileServicePort::receive`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FinalizeState {
    /// Still accepting file intakes.
    Open,
    /// Suffix frozen by `receive` (or lazily at `cross_file`).
    Finalized,
}

/// Exclusive ending byte offset into [`PackedSuffix::bytes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SuffixEnd(pub usize);

/// Flat contiguous storage for finalized transfer-world word spellings using two allocations
/// instead of one heap allocation per word.
#[derive(Debug, Default)]
pub(crate) struct PackedSuffix {
    /// Concatenated raw byte spellings of all stored words.
    pub bytes: Bytes,
    /// Cumulative exclusive ending byte offsets into `bytes` (one entry per stored word).
    pub ends: Vec<SuffixEnd>,
}

/// Per-file project notes paired with their claiming language.
#[derive(Clone, Debug)]
pub struct LanguageNotes {
    /// Language that emitted the notes.
    pub language: LanguageNumber,
    /// Opaque language notes payload.
    pub bytes: Bytes,
}

/// Owned copy of one per-file [`crate::scan::types::CutFrontier`].
#[derive(Clone, Debug)]
pub enum OwnedCutFrontier {
    /// Cut inputs produced rows with optional per-file partial reads.
    Rows {
        /// One carried input per cut crossing in crossing order.
        inputs: Box<[CarriedInput]>,
        /// Per-file partial reads affecting this binding.
        partial: Box<[PartialRead]>,
    },
    /// Every cut input was empty, with optional per-file partial reads.
    Empty {
        /// Per-file partial reads affecting this binding.
        partial: Box<[PartialRead]>,
    },
    /// File failed syntax parsing; closed rules skip it.
    SyntaxRejected,
    /// File refused with a fatal error; closed rules propagate it.
    Refused(FileRefusal),
}

/// Per-file witness recording that scan dispatch delivered frontiers for `(file, request)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DispatchedRequest {
    /// File identifier in scan/request numbering.
    pub file: FileId,
    /// Request ordinal that completed cut dispatch on `file`.
    pub request: RequestPlace,
}

/// Packed carried block stored with its [`CarriedBlock`] identifier.
pub(crate) struct CarriedEntry<K> {
    /// Carried block identity within the file.
    pub block: CarriedBlock,
    /// Packed block in transfer-world numbering.
    pub packed: K,
}

/// One frontier recorded for a `(file, binding, request)` triple during scanning.
#[derive(Clone, Debug)]
pub(crate) struct FrontierRecord {
    /// File identifier.
    pub file: FileId,
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Owned cut frontier payload.
    pub part: OwnedCutFrontier,
}

/// Committed data for one non-silent file inside a worker's [`Handover`].
pub(crate) struct FileHandoverRecord<S>
where
    S: Tables,
{
    /// File identifier passed to `CrossFileSinkServicePort`.
    pub file: FileId,
    /// Packed carried blocks published for this file in publication order.
    pub blocks: Box<[CarriedEntry<S::Packed>]>,
    /// Cut frontiers emitted for this file.
    pub frontiers: Box<[FrontierRecord]>,
    /// Per-file project notes if `notes` was called.
    pub notes: Option<LanguageNotes>,
    /// Manifest text if `manifest` was called.
    pub manifest: Option<ManifestText>,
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

/// Owned repository authority key used to match retained closed populations across calls.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OwnedAuthority {
    /// Host-supplied in-memory project.
    Given,
    /// Native disk base path.
    Disk(PathBuf),
}

/// Deterministic 128-bit digest of inventory read states, per-file notes, and manifests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct InventoryInputsDigest(pub [u64; 2]);

/// Full cache key matching a retained closed population across lint calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedPopulationKey {
    /// Repository root path.
    pub root: RootPath,
    /// Owned authority (`Given` or native base path).
    pub authority: OwnedAuthority,
    /// Caller's pre-checked root usability verdict.
    pub root_check: ProjectRoot,
    /// Declared or undeclared search scope and ordered roots.
    pub scope: ProjectSearchScope,
    /// Host overlay inventory and completeness.
    pub given_inventory: GivenProjectInventory,
    /// Ordered repository inventory paths.
    pub inventory: Vec<FilePath>,
    /// Sorted deduplicated union of wanted project relations.
    pub wanted: Vec<Relation>,
    /// Digest of inventory read states, per-file notes, and manifests.
    pub inputs_digest: InventoryInputsDigest,
}

/// Per-request closed project population resolution carried within a single `cross_file` call.
#[derive(Clone, Debug)]
pub enum ProjectPopulationSlot {
    /// Request or rule reads no project relations.
    None,
    /// Successfully collected population retained for this active run at this slot index.
    Active(Count),
    /// Closed collection refused during this call (never stored in [`ClosedPopulations`]).
    Refused(FileRefusal),
}

/// One partial read recorded during closed project collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedPartial {
    /// Relation reported partial.
    pub(crate) relation: Relation,
    /// Repository or file path scope of the partial read.
    pub(crate) at: PartialPlace,
    /// Explanatory diagnostic cause.
    pub(crate) cause: PartialCause,
    /// Scope of rows that may be missing.
    pub(crate) lacking: Missing,
}

/// Packed closed project tables, word snapshot, path numbering, partials, refusals, and proof.
pub struct CollectedPopulation<K>
where
    K: Send + Sync + 'static,
{
    /// Packed project tables keyed by catalog [`Relation`].
    pub(crate) tables: BTreeMap<Relation, K>,
    /// Frozen symbol dictionary decoding `Symbol` cells in `tables`.
    pub(crate) words: FrozenDictionary,
    /// Repository and unlisted file paths indexed by `File` cells in `tables`.
    pub(crate) paths: Vec<FilePath>,
    /// Partial reads recorded during collection.
    pub(crate) partials: Vec<CollectedPartial>,
    /// Refused manifests and unreadable inventory files.
    pub(crate) refused: Vec<Refused>,
    /// Consulted project dependencies including unlisted paths.
    pub(crate) consulted: Vec<ProjectDependency>,
    /// Observed entry states recorded during collection.
    pub(crate) observed: Vec<EntryObservation>,
}

/// One cached closed project population entry keyed by [`ClosedPopulationKey`].
pub(crate) struct CachedPopulation<K>
where
    K: Send + Sync + 'static,
{
    /// Cache key capturing root, authority, root check, scope, inventory, wanted relations, and input digest.
    pub key: ClosedPopulationKey,
    /// Successfully collected population (refusals are never cached).
    pub population: Arc<CollectedPopulation<K>>,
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

/// Whether requests inside a coalesced group share the exact union or request distinct subsets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WantedSubsets {
    /// Every request in the group asks for the full union wanted set.
    Shared,
    /// At least one request asks for a strict subset of the group union.
    Distinct,
}

/// Whether two [`ProjectAuthority`] values denote the same repository authority.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AuthorityMatch {
    /// Both requests read the same authority.
    Same,
    /// Requests target distinct authorities.
    Different,
}

/// Whether two requests share identical closed-project collection inputs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InputMatch {
    /// Collection inputs match exactly and can share one closed collection pass.
    Same,
    /// Collection inputs differ and must be collected separately.
    Different,
}
