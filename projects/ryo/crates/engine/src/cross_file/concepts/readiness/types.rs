//! Readiness verdict, readiness request descriptor, cut presence, and per-file `Locate` cache
//! types.

use crate::completeness::types::IncompleteRead;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::CollectedPopulation;
use crate::cross_file::types::{CrossFilePartial, RequestFile};
use crate::scan::types::BindingPlace;

use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RuleCoverage;
use ryo_relations::cells::types::FileId;
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use std::collections::VecDeque;

/// Whether a rule's plan is cut across per-file and cross-file phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutPresence {
    /// Whole rule executes in the cross-file phase without per-file frontiers.
    Uncut,
    /// Rule has a split cut consuming per-file frontiers.
    Split,
}

/// Ordered admitted file identifiers resolved against the sorted project inventory.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdmittedFileIds(pub Vec<FileId>);

impl core::ops::Deref for AdmittedFileIds {
    type Target = Vec<FileId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for AdmittedFileIds {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[FileId]> for AdmittedFileIds {
    fn as_ref(&self) -> &[FileId] {
        &self.0
    }
}

impl From<Vec<FileId>> for AdmittedFileIds {
    fn from(value: Vec<FileId>) -> Self {
        Self(value)
    }
}

impl IntoIterator for AdmittedFileIds {
    type Item = FileId;
    type IntoIter = std::vec::IntoIter<FileId>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl PartialEq<Vec<FileId>> for AdmittedFileIds {
    fn eq(&self, other: &Vec<FileId>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[FileId]> for AdmittedFileIds {
    fn eq(&self, other: &[FileId]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[FileId; N]> for AdmittedFileIds {
    fn eq(&self, other: &[FileId; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

/// Ordered source places located for each candidate row of a cross-file emit table.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidatePlaces(pub Vec<crate::answers::types::AnswerPlace>);

impl core::ops::Deref for CandidatePlaces {
    type Target = Vec<crate::answers::types::AnswerPlace>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for CandidatePlaces {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[crate::answers::types::AnswerPlace]> for CandidatePlaces {
    fn as_ref(&self) -> &[crate::answers::types::AnswerPlace] {
        &self.0
    }
}

impl From<Vec<crate::answers::types::AnswerPlace>> for CandidatePlaces {
    fn from(value: Vec<crate::answers::types::AnswerPlace>) -> Self {
        Self(value)
    }
}

impl IntoIterator for CandidatePlaces {
    type Item = crate::answers::types::AnswerPlace;
    type IntoIter = std::vec::IntoIter<crate::answers::types::AnswerPlace>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl PartialEq<Vec<crate::answers::types::AnswerPlace>> for CandidatePlaces {
    fn eq(&self, other: &Vec<crate::answers::types::AnswerPlace>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[crate::answers::types::AnswerPlace]> for CandidatePlaces {
    fn eq(&self, other: &[crate::answers::types::AnswerPlace]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[crate::answers::types::AnswerPlace; N]> for CandidatePlaces {
    fn eq(&self, other: &[crate::answers::types::AnswerPlace; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

/// Readiness outcome of inspecting a request's frontiers, project partials, and skipped files.
#[derive(Debug)]
pub enum ReadinessVerdict {
    /// Rule is withheld (empty listed request with frontier, or every listed file syntax-rejected).
    Withheld {
        /// Ordered partials including withheld-skip diagnostics.
        partial: Vec<CrossFilePartial>,
        /// Sorted syntax-rejected files (empty for empty-listed withheld case).
        skipped: Vec<FilePath>,
    },
    /// Rule is ready to evaluate over its joined inputs.
    Ready {
        /// Ordered partial reads carried onto the rule answer.
        partial: Vec<CrossFilePartial>,
        /// Sorted syntax-rejected files.
        skipped: Vec<FilePath>,
        /// Plan-node incomplete reads fed to `restrict_uncertain`.
        incomplete: Vec<IncompleteRead>,
    },
}

/// Inputs describing one rule's readiness check in a cross-file request.
#[derive(Debug)]
pub struct ReadinessRequest<'a, S>
where
    S: Tables,
{
    /// Loaded programs resolving base inputs for `rule`.
    pub(crate) programs: &'a Programs,
    /// Rule ordinal within `programs`.
    pub(crate) rule: RuleOrdinal,
    /// Coverage descriptor naming read relations.
    pub(crate) coverage: &'a RuleCoverage,
    /// Canonical binding place.
    pub(crate) binding: BindingPlace,
    /// Request ordinal.
    pub(crate) request: RequestPlace,
    /// Listed subject files for this request.
    pub(crate) files: &'a [RequestFile<'a>],
    /// Repository inventory paths.
    pub(crate) inventory: &'a [FilePath],
    /// Whether this rule is split or uncut.
    pub(crate) cut_presence: CutPresence,
    /// Optional closed project population collected for this request.
    pub(crate) population: Option<&'a CollectedPopulation<S::Packed>>,
    /// Coordinator-joined handovers holding per-file frontiers.
    pub(crate) joined: &'a JoinedHandovers<S>,
}

/// Per-file `Locate` table owning the template locator and measuring adapter.
pub(crate) struct PerFileLocators<L, I> {
    /// Template locator cloned once per newly seen file.
    pub template: L,
    /// Active per-file locators keyed by joined file ordinal.
    pub per_file: FxHashMap<FileId, L>,
    /// Measuring adapter recording `cross_file.locate.next_file`.
    pub instruments: I,
}

/// Outcome of lazily reading one on-disk file's bytes for cross-file span location.
pub(crate) enum CachedDiskSource {
    /// Source bytes read cleanly and retained within the shard's byte budget.
    Bytes(Bytes),
    /// Source bytes could not be read; negatively cached to avoid per-row retry I/O.
    Unavailable,
}

/// Per-shard locator cache keeping one `Locate` clone per file ID and byte-budgeted lazy disk bytes.
pub struct LocateCache<L, I> {
    /// Per-file locator table.
    pub(crate) locators: PerFileLocators<L, I>,
    /// Lazily loaded disk bytes (or negative `Unavailable` tombstones) for files emitting cross-file findings.
    pub(crate) on_disk_bytes: FxHashMap<FileId, CachedDiskSource>,
    /// FIFO insertion order of resident `CachedDiskSource::Bytes` entries for bounded eviction.
    pub(crate) on_disk_order: VecDeque<FileId>,
    /// Cumulative byte count of resident `CachedDiskSource::Bytes` entries.
    pub(crate) on_disk_bytes_total: Count,
    /// Per-shard byte budget above which oldest resident disk byte entries are evicted.
    pub(crate) on_disk_byte_budget: Count,
}

/// Collaborators owned by `ReadinessService`.
pub(super) struct ReadinessPolicies<C, A, I> {
    /// Shared relation catalog metadata.
    pub(super) relations: C,
    /// Shared operator catalog metadata.
    pub(super) operators: A,
    /// Recorder for candidate locations.
    pub(super) instruments: I,
}

/// File metadata identifying one cut frontier slot inspected by `ReadinessService`.
pub(super) struct FrontierTarget<'a> {
    /// File identifier in request numbering.
    pub(super) file_id: FileId,
    /// Repository-relative path of the file.
    pub(super) path: SourcePath<'a>,
    /// Map resolving repository paths to joined file identifiers.
    pub(super) path_ids: &'a FxHashMap<FilePath, FileId>,
}
