//! Public request, input, project authority, shard addressing, and answer types for `cross_file`.
use super::concepts::carry::types::Handover;
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_BUDGET_CHECK, POINT_CARRY_JOIN, POINT_CROSS_FILE,
    POINT_EVALUATE_BIND_HOSTED, POINT_EVALUATE_FRAME, POINT_EVALUATE_MEMO_HIT,
    POINT_EVALUATE_MEMO_MISS, POINT_EVALUATE_PROGRAM, POINT_EVALUATE_PUBLISH, POINT_EVALUATE_SETUP,
    POINT_JOINED_INPUTS, POINT_JOINED_NUMBER, POINT_LAST_READER_COUNT, POINT_LAST_READER_RELEASE,
    POINT_LOCATE, POINT_LOCATE_NEXT_FILE, POINT_POPULATION_COLLECT, POINT_POPULATION_ENTRIES,
    POINT_POPULATION_FILE_TABLES, POINT_POPULATION_FILES, POINT_POPULATION_NUMBERS,
    POINT_POPULATION_OBSERVE, POINT_POPULATION_PROVIDER, POINT_PROJECT_POPULATION, POINT_RECEIVE,
    POINT_REPEATS_PRIOR, POINT_SHARE, POINT_SPREAD, POINT_SPREAD_JOB, WIRE_OUTCOME_EXCEEDS,
    WIRE_OUTCOME_FITS, WIRE_OUTCOME_READ_ERROR,
};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead, RuleAnswer};
use crate::scan::types::{FileBytes, RequestPlace, ScanBinding};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::{
    EntryObservation, FilePath, GivenProjectInventory, ProjectDependency, ProjectSearchScope,
    Refused, RootPath, SourcePath, ToolMessage,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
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

impl From<CrossFilePoint> for PointName {
    fn from(value: CrossFilePoint) -> Self {
        match value {
            CrossFilePoint::ProjectPopulation => {
                const { instrumentation::point_literal(POINT_PROJECT_POPULATION) }
            }
            CrossFilePoint::BudgetCheck => {
                const { instrumentation::point_literal(POINT_BUDGET_CHECK) }
            }
            CrossFilePoint::PopulationFiles => {
                const { instrumentation::point_literal(POINT_POPULATION_FILES) }
            }
            CrossFilePoint::PopulationEntries => {
                const { instrumentation::point_literal(POINT_POPULATION_ENTRIES) }
            }
            CrossFilePoint::PopulationObserve => {
                const { instrumentation::point_literal(POINT_POPULATION_OBSERVE) }
            }
            CrossFilePoint::PopulationNumbers => {
                const { instrumentation::point_literal(POINT_POPULATION_NUMBERS) }
            }
            CrossFilePoint::PopulationProvider => {
                const { instrumentation::point_literal(POINT_POPULATION_PROVIDER) }
            }
            CrossFilePoint::PopulationCollect => {
                const { instrumentation::point_literal(POINT_POPULATION_COLLECT) }
            }
            CrossFilePoint::PopulationFileTables => {
                const { instrumentation::point_literal(POINT_POPULATION_FILE_TABLES) }
            }
            CrossFilePoint::Receive => const { instrumentation::point_literal(POINT_RECEIVE) },
            CrossFilePoint::CrossFile => const { instrumentation::point_literal(POINT_CROSS_FILE) },
            CrossFilePoint::CarryJoin => const { instrumentation::point_literal(POINT_CARRY_JOIN) },
            CrossFilePoint::LastReaderCount => {
                const { instrumentation::point_literal(POINT_LAST_READER_COUNT) }
            }
            CrossFilePoint::JoinedInputs => {
                const { instrumentation::point_literal(POINT_JOINED_INPUTS) }
            }
            CrossFilePoint::RepeatsPrior => {
                const { instrumentation::point_literal(POINT_REPEATS_PRIOR) }
            }
            CrossFilePoint::JoinedNumber => {
                const { instrumentation::point_literal(POINT_JOINED_NUMBER) }
            }
            CrossFilePoint::EvaluateProgram => {
                const { instrumentation::point_literal(POINT_EVALUATE_PROGRAM) }
            }
            CrossFilePoint::EvaluateBindHosted => {
                const { instrumentation::point_literal(POINT_EVALUATE_BIND_HOSTED) }
            }
            CrossFilePoint::EvaluateSetup => {
                const { instrumentation::point_literal(POINT_EVALUATE_SETUP) }
            }
            CrossFilePoint::EvaluateMemoHit => {
                const { instrumentation::point_literal(POINT_EVALUATE_MEMO_HIT) }
            }
            CrossFilePoint::EvaluateMemoMiss => {
                const { instrumentation::point_literal(POINT_EVALUATE_MEMO_MISS) }
            }
            CrossFilePoint::EvaluateFrame => {
                const { instrumentation::point_literal(POINT_EVALUATE_FRAME) }
            }
            CrossFilePoint::EvaluatePublish => {
                const { instrumentation::point_literal(POINT_EVALUATE_PUBLISH) }
            }
            CrossFilePoint::Locate => const { instrumentation::point_literal(POINT_LOCATE) },
            CrossFilePoint::LastReaderRelease => {
                const { instrumentation::point_literal(POINT_LAST_READER_RELEASE) }
            }
            CrossFilePoint::Spread => const { instrumentation::point_literal(POINT_SPREAD) },
            CrossFilePoint::SpreadJob => const { instrumentation::point_literal(POINT_SPREAD_JOB) },
            CrossFilePoint::Share => const { instrumentation::point_literal(POINT_SHARE) },
            CrossFilePoint::LocateNextFile => {
                const { instrumentation::point_literal(POINT_LOCATE_NEXT_FILE) }
            }
        }
    }
}

/// Closed vocabulary of cross-file measurement count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CrossFileCount {
    /// Input rows, blocks, or inventory entries.
    RowsIn,
    /// Output rows, blocks, or per-file rules.
    RowsOut,
}

impl From<CrossFileCount> for CountName {
    fn from(value: CrossFileCount) -> Self {
        match value {
            CrossFileCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            CrossFileCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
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

impl From<CrossFileOutcome> for OutcomeName {
    fn from(value: CrossFileOutcome) -> Self {
        match value {
            CrossFileOutcome::Fits => const { instrumentation::outcome_literal(WIRE_OUTCOME_FITS) },
            CrossFileOutcome::Exceeds => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_EXCEEDS) }
            }
            CrossFileOutcome::ReadError => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_READ_ERROR) }
            }
        }
    }
}

/// Zero-based interleaved shard ordinal passed to [`super::concepts::spread::types::CrossFileJobs::run_shard`].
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

impl<S> Debug for Handovers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_tuple(stringify!(Handovers))
            .field(&self.0.len())
            .finish()
    }
}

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
    /// Each file's visit reads its slice via `ProjectTables`.
    PerFile,
    /// The rule reads the project only in `CrossFileServicePort::cross_file`.
    WholeProject,
}

/// Budget verdict returned by `RuleBudgetServicePort::check` for one cross-file rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BudgetCheck {
    /// The rule runs.
    Fits,
    /// The rule answers `RuleAnswer::Refused(FileRefusal::OverBudget)`.
    Exceeds,
}

/// Repository inputs needed by both per-file and closed project reads.
pub struct ProjectInputs<'a, O> {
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
    /// Live observation bridge for candidate entry states.
    pub observe: &'a O,
}

impl<O> Debug for ProjectInputs<'_, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ProjectInputs))
            .field(stringify!(root), &self.root)
            .field(stringify!(authority), &self.authority)
            .field(stringify!(root_check), &self.root_check)
            .field(stringify!(inventory), &self.inventory.len())
            .field(stringify!(scope), &self.scope)
            .finish_non_exhaustive()
    }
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

impl<'r> From<&'r RequestFile<'_>> for SourcePath<'r> {
    fn from(file: &'r RequestFile<'_>) -> Self {
        match file {
            RequestFile::Read { path, .. }
            | RequestFile::OnDisk { path, .. }
            | RequestFile::Absent { path, .. } => *path,
            RequestFile::Unread { refused, .. } => SourcePath::from(refused.path.as_ref()),
        }
    }
}
impl AsRef<FileId> for RequestFile<'_> {
    fn as_ref(&self) -> &FileId {
        match self {
            RequestFile::Read { file, .. }
            | RequestFile::OnDisk { file, .. }
            | RequestFile::Unread { file, .. }
            | RequestFile::Absent { file, .. } => file,
        }
    }
}

/// One request inside a call's cross-file run.
pub struct CrossFileRequest<'r, H, O> {
    /// Loaded programs resolving `ClosedRule::rule` ordinals.
    pub programs: &'r Programs,
    /// Original request position in the call.
    pub request: RequestPlace,
    /// Project inputs for closed collection, inventory numbering, and skipped paths.
    pub inputs: ProjectInputs<'r, O>,
    /// Admitted cross-file rules executed for this request.
    pub rules: &'r [ClosedRule],
    /// Independent read outcome for each full `inputs.inventory` slot.
    pub inventory_files: &'r [RequestFile<'r>],
    /// Request's listed subject files in path order.
    pub files: &'r [RequestFile<'r>],
    /// Host table suppliers indexed by `HostSource::supplier`.
    pub hosted: &'r [H],
}

impl<H, O> Debug for CrossFileRequest<'_, H, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileRequest))
            .field(stringify!(request), &self.request)
            .field(stringify!(rules), &self.rules.len())
            .field(stringify!(inventory_files), &self.inventory_files.len())
            .field(stringify!(files), &self.files.len())
            .field(stringify!(hosted), &self.hosted.len())
            .finish_non_exhaustive()
    }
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

impl<H, O> Debug for CrossFileRun<'_, H, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileRun))
            .field(stringify!(requests), &self.requests.len())
            .field(stringify!(bindings), &self.bindings.len())
            .field(stringify!(registered_work), &self.registered_work)
            .finish()
    }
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

impl<S> Debug for CrossFileAnswer<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileAnswer))
            .field(stringify!(request), &self.request)
            .field(stringify!(rule), &self.rule)
            .field(stringify!(answer), &self.answer)
            .field(stringify!(skipped), &self.skipped)
            .field(stringify!(partial), &self.partial)
            .finish()
    }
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

impl<S> Debug for CrossFileAnswers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileAnswers))
            .field(stringify!(rules), &self.rules.len())
            .field(stringify!(dependencies), &self.dependencies.len())
            .field(stringify!(unread), &self.unread.len())
            .finish()
    }
}

/// Per-coordinator workers sharing a single set of selected catalogs and instrumentation.
pub(crate) struct CrossFileWorkers<Transfer, Collect, Frame, Shard, Readers> {
    /// Handovers and transfers.
    pub(crate) carry: Transfer,
    /// Project input collection.
    pub(crate) project_collect: Collect,
    /// Request framing.
    pub(crate) framing: Frame,
    /// Per-shard evaluation.
    pub(crate) evaluate: Shard,
    /// Last-reader release.
    pub(crate) last_reader: Readers,
}
