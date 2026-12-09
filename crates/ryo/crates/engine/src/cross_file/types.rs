//! Public request, input, project authority, shard addressing, and answer types for `cross_file`.

use super::concepts::carry::types::Handover;
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead, RuleAnswer};
use crate::scan::types::{FileBytes, RequestPlace, ScanBinding};
use core::fmt;
use ryo_language::{
    EntryObservation, FilePath, FileProject, GivenProjectInventory, ProjectDependency,
    ProjectSearchScope, Refused, RootPath, SourcePath, ToolMessage,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::FileId;
use ryo_table::{Count, Tables};
use std::path::Path;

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

/// Every worker's finalized hand-over handed once to `CrossFile::cross_file`.
pub struct Handovers<S>(pub Vec<Handover<S>>)
where
    S: Tables;

impl<S> fmt::Debug for Handovers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
    /// The rule reads the project only in `CrossFile::cross_file`.
    WholeProject,
}

/// Budget verdict returned by `RuleBudget::check` for one cross-file rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BudgetCheck {
    /// The rule runs.
    Fits,
    /// The rule answers `RuleAnswer::Refused(FileRefusal::OverBudget)`.
    Exceeds,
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
    /// Live observation bridge for candidate entry states.
    pub observe: &'a dyn FileProject,
}

impl fmt::Debug for ProjectInputs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
pub struct CrossFileRequest<'r, H> {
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
}

impl<H> fmt::Debug for CrossFileRequest<'_, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
pub struct CrossFileRun<'r, H> {
    /// All requests participating in this call.
    pub requests: &'r [CrossFileRequest<'r, H>],
    /// Shared canonical binding registry indexed by `ClosedRule::binding`.
    pub bindings: &'r [ScanBinding],
    /// Total registered work before closed filtering (for cohort spread threshold checks).
    pub registered_work: Count,
}

impl<H> fmt::Debug for CrossFileRun<'_, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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

impl<S> fmt::Debug for CrossFileAnswer<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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

/// Complete output of `CrossFile::cross_file` for one call.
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

impl<S> fmt::Debug for CrossFileAnswers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CrossFileAnswers))
            .field(stringify!(rules), &self.rules.len())
            .field(stringify!(dependencies), &self.dependencies.len())
            .field(stringify!(unread), &self.unread.len())
            .finish()
    }
}
