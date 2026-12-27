//! Linked adapter implementation and factory for `LanguagePort`.
use super::constants::{OBSERVATION_RECEIPT_DIFFERS, TWO_LANGUAGES_UNLISTED};
use super::errors::LanguageError;
use super::interface::LanguagePortServicePort;
use super::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
use crate::author::types::{
    ByteSlice, FilePath, ProjectDependency, ProjectDependencyState, ProjectEntries, ToolMessage,
};
use crate::connection::concepts::languages::interface::LanguagesServicePort;
use crate::connection::concepts::manifest::types::{ProjectRequest, Refused};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::project_rows::interface::ProjectRowsServicePort;
use crate::connection::concepts::project_rows::types::{ProjectFileRows, ProjectOutput};
use crate::connection::concepts::vocabulary::types::{LinkedName, LinkedNames, UnknownReasons};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use crate::connection::types::Coverage;
use crate::connection::types::LanguageConnection;
use crate::project::concepts::linked::interface::LinkedServicePort as _;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use rustc_hash::FxHashSet;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::terms::types::UnknownName;
use std::ffi::OsStr;
use std::path::Path;

/// Four little-endian bytes encoding a 32-bit language index.
type LeWordBytes = [u8; 4];

impl LanguageNumber {
    /// Constructs a `LanguageNumber` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded language number drops the index"]
    pub const fn from_le_bytes(bytes: LeWordBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

/// Concrete `LanguagePort` service over linked languages and an instruments kit.
#[derive(Debug)]
pub(super) struct LanguagePortService<L, R, I> {
    /// Ordered linked languages.
    languages: L,
    /// Validated batch delivery.
    delivery: R,
    /// Measuring adapter injected by the edge.
    instruments: I,
}

impl<L: LanguagesServicePort, R: ProjectRowsServicePort + Send + Sync, I: Instruments>
    LanguagePortService<L, R, I>
{
    /// Builds the `LanguagePort` service over the linked languages and measuring kit.
    #[must_use = "discarding the service drops the configured language port"]
    pub(super) fn new(languages: L, delivery: R, instruments: I) -> Self {
        Self {
            languages,
            delivery,
            instruments,
        }
    }

    /// Measure normalization only when multiple candidates require sorting.
    fn normalize_candidates(&self, entries: &mut ProjectEntries) {
        if entries.0.len() < 2 {
            return;
        }
        let count = CountAmount::from(u64::try_from(entries.0.len()).unwrap_or(u64::MAX));
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectCandidates));
        entries.0.sort_unstable();
        entries.0.dedup();
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: count,
            }],
        );
    }
    /// Check whether the indexed language answers any requested relation.
    fn language_wants_project(&self, index: LanguageNumber, wanted: &[Relation]) -> ProjectDemand {
        let Some(language) = self
            .languages
            .connections()
            .get(usize::try_from(u32::from(index)).unwrap_or(usize::MAX))
        else {
            return ProjectDemand::Skipped;
        };
        for &relation in wanted {
            if language.as_ref().project.coverage(relation) == Coverage::Answers {
                return ProjectDemand::Needed;
            }
        }
        ProjectDemand::Skipped
    }

    /// Runs the per-language project loop and validates receipts and unlisted manifests before draining rows.
    fn run_project(
        &self,
        project: &ProjectToRead<'_>,
        out: &mut ProjectOutput<'_>,
    ) -> Result<ProjectAnswer, LanguageError> {
        let connections = self.languages.connections();
        let mut buffered = ProjectFileRows::empty();
        let mut verified_receipt = None;
        let mut refused_batches: Vec<(usize, Vec<Refused>)> = Vec::with_capacity(connections.len());
        let mut unlisted_tracker = UnlistedTracker::empty();
        let mut consulted: Vec<ProjectDependency> = Vec::new();
        let mut notes_buf = NotesBuffer::empty();
        let mut loop_error: Option<ProjectLoopFailure> = None;

        for (index, language) in connections.iter().enumerate() {
            let number = LanguageNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            if self.language_wants_project(number, project.wanted) == ProjectDemand::Skipped {
                continue;
            }
            notes_buf.fill_for(project.notes, number);
            let request = borrowed_project_request(project, notes_buf.as_slice());
            let resolved = match language.as_ref().project.project(
                &request,
                ProjectOutput {
                    symbols: out.symbols,
                    rows: &mut buffered,
                },
            ) {
                Ok(resolved) => resolved,
                Err(error) => {
                    loop_error = Some(ProjectLoopFailure::Provider(error));
                    break;
                }
            };
            if resolved.observed_entries.as_slice() != request.observed_entries.as_ref() {
                loop_error = Some(ProjectLoopFailure::ReceiptDiffers);
                break;
            }
            // Reuse a verified answer. No provider runs when the requested relations are unsupported.
            verified_receipt = Some(resolved.observed_entries);
            consulted.extend(resolved.consulted);
            if unlisted_tracker.merge(resolved.unlisted) == UnlistedMerge::Conflict {
                loop_error = Some(ProjectLoopFailure::UnlistedConflict);
                break;
            }
            if !resolved.refused.is_empty() {
                refused_batches.push((index, resolved.refused));
            }
        }

        if let Some(failure) = loop_error {
            let reason = match failure {
                ProjectLoopFailure::Provider(error) => ToolMessage::from(error.to_string()),
                ProjectLoopFailure::ReceiptDiffers => {
                    ToolMessage::from(OBSERVATION_RECEIPT_DIFFERS.to_owned())
                }
                ProjectLoopFailure::UnlistedConflict => {
                    ToolMessage::from(TWO_LANGUAGES_UNLISTED.to_owned())
                }
            };
            return Err(LanguageError::Manifest { reason });
        }

        let refused: Vec<RefusedManifest> = refused_batches
            .into_iter()
            .flat_map(|(index, entries)| {
                let name = connections
                    .get(index)
                    .map(|conn| &conn.as_ref().identity.name);
                entries.into_iter().filter_map(move |entry| {
                    name.map(|language| RefusedManifest {
                        language: language.clone(),
                        path: entry.path,
                        reason: entry.reason,
                    })
                })
            })
            .collect();
        let unlisted = unlisted_tracker.into_sorted_vec();

        consulted.sort_unstable_by(|left, right| {
            let state_key = |state: ProjectDependencyState| match state {
                ProjectDependencyState::Missing => (0_u8, 0_u128),
                ProjectDependencyState::Present(digest) => (1_u8, u128::from(digest)),
            };
            left.path
                .cmp(&right.path)
                .then_with(|| state_key(left.state).cmp(&state_key(right.state)))
        });
        consulted.dedup();
        self.delivery.deliver(buffered, out.rows);

        Ok(ProjectAnswer {
            refused,
            unlisted,
            consulted,
            observed_entries: verified_receipt
                .unwrap_or_else(|| project.observed_entries.as_ref().to_vec()),
        })
    }
}
/// Deferred failure captured while aggregating per-language project answers.
enum ProjectLoopFailure {
    /// One language project provider returned an error.
    Provider(crate::connection::errors::ProjectError),
    /// Provider returned an observation receipt that disagreed with the request.
    ReceiptDiffers,
    /// Two languages disagreed on the set of unlisted manifests.
    UnlistedConflict,
}

/// Outcome of merging one language's unlisted manifests into the aggregated list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum UnlistedMerge {
    /// Incoming unlisted manifests agreed with or populated the aggregate.
    Accepted,
    /// Incoming unlisted manifests conflicted with a prior language's list.
    Conflict,
}

/// Retained capacity cap for per-project scratch buffers.
const RETAIN_SCRATCH_CAP: usize = 512_usize;

/// Deduplicated unlisted-manifest accumulator verifying cross-language agreement without in-loop sorting.
struct UnlistedTracker {
    /// First non-empty unlisted set seen in this project run.
    accepted: FxHashSet<FilePath>,
    /// Reusable scratch set for comparing subsequent languages' unlisted sets.
    scratch: FxHashSet<FilePath>,
}

impl UnlistedTracker {
    /// Creates an empty tracker with no accepted unlisted manifests.
    fn empty() -> Self {
        Self {
            accepted: FxHashSet::default(),
            scratch: FxHashSet::default(),
        }
    }

    /// Merges one language's unlisted manifests, reporting a conflict when two non-empty sets differ.
    fn merge(&mut self, incoming: Vec<FilePath>) -> UnlistedMerge {
        if incoming.is_empty() {
            return UnlistedMerge::Accepted;
        }
        if self.accepted.is_empty() {
            self.accepted.extend(incoming);
            return UnlistedMerge::Accepted;
        }
        self.scratch.clear();
        if self.scratch.capacity() > RETAIN_SCRATCH_CAP {
            self.scratch.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.scratch.extend(incoming);
        if self.accepted == self.scratch {
            UnlistedMerge::Accepted
        } else {
            UnlistedMerge::Conflict
        }
    }

    /// Materializes the accepted unlisted manifests in sorted order once after the loop.
    fn into_sorted_vec(self) -> Vec<FilePath> {
        let mut out: Vec<FilePath> = self.accepted.into_iter().collect();
        out.sort_unstable();
        out
    }
}

/// Reusable buffer projecting per-file notes for one language index.
struct NotesBuffer<'a>(Vec<ByteSlice<'a>>);

impl<'a> NotesBuffer<'a> {
    /// Creates an empty reusable notes slice buffer.
    const fn empty() -> Self {
        Self(Vec::new())
    }

    /// Borrows the populated note slices.
    fn as_slice(&self) -> &[ByteSlice<'a>] {
        &self.0
    }

    /// Populates `self` with borrowed per-file note slices authored by `number`, borrowing `&[]` for others.
    fn fill_for(&mut self, notes: &'a [FileNote], number: LanguageNumber) {
        self.0.clear();
        if self.0.capacity() > RETAIN_SCRATCH_CAP {
            self.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.0.reserve(notes.len());
        for entry in notes {
            let slice = match entry {
                FileNote::Written {
                    language,
                    notes: written,
                } if *language == number => ByteSlice::from(written),
                FileNote::Written { .. } | FileNote::Unwritten => ByteSlice::from(&[][..]),
            };
            self.0.push(slice);
        }
    }
}

/// Constructs a zero-clone borrowed `ProjectRequest` over `project` and `notes`.
fn borrowed_project_request<'a>(
    project: &'a ProjectToRead<'a>,
    notes: &'a [ByteSlice<'a>],
) -> ProjectRequest<'a> {
    ProjectRequest {
        root: project.root,
        repository: project.repository,
        search_scope: project.search_scope,
        given_inventory: project.given_inventory,
        observed_entries: project.observed_entries,
        manifests: project.manifests,
        files: project.files,
        notes,
        wanted: project.wanted,
    }
}

/// Whether a linked language declares support for any relation in a project request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProjectDemand {
    /// Language answers at least one requested project relation.
    Needed,
    /// Language answers none of the requested project relations and can be skipped.
    Skipped,
}

impl<L: LanguagesServicePort, R: ProjectRowsServicePort + Send + Sync, I: Instruments>
    LanguagePortServicePort for LanguagePortService<L, R, I>
{
    type Walk = L::Walk;
    type Project = L::Project;
    type Instruments = I;
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
        self.languages.connections()
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        self.languages.collect()
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(
            self.languages
                .connections()
                .iter()
                .map(|connection| {
                    let name = connection.as_ref().identity.name.as_ref();
                    let build = connection.as_ref().identity.build.as_ref();
                    let mut label = String::with_capacity(
                        name.len()
                            .saturating_add(1_usize)
                            .saturating_add(build.len()),
                    );
                    label.push_str(name);
                    label.push(' ');
                    label.push_str(build);
                    LinkedName::from(label)
                })
                .collect(),
        )
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        mut out: ProjectOutput<'_>,
    ) -> Result<ProjectAnswer, LanguageError> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::Project));
        let outcome = self.run_project(project, &mut out);
        let consulted_count = match &outcome {
            Ok(answer) => u64::try_from(answer.consulted.len()).unwrap_or(u64::MAX),
            Err(_) => 0_u64,
        };
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Consulted),
                value: CountAmount::from(consulted_count),
            }],
        );
        outcome
    }

    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectEntries));
        let mut collected = ProjectEntries::empty();
        let mut notes_buf = NotesBuffer::empty();
        for (index, language) in self.languages.connections().iter().enumerate() {
            let number = LanguageNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            if self.language_wants_project(number, project.wanted) == ProjectDemand::Skipped {
                continue;
            }
            notes_buf.fill_for(project.notes, number);
            let request = borrowed_project_request(project, notes_buf.as_slice());
            language
                .as_ref()
                .project
                .project_entries(&request, &mut collected);
        }
        self.normalize_candidates(&mut collected);
        let entry_count = u64::try_from(collected.0.len()).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: CountAmount::from(entry_count),
            }],
        );
        collected
    }

    fn reads_manifest(&self, path: &FilePath) -> ManifestReading {
        let spelling = path.as_ref();
        let file_name = Path::new(spelling)
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or(spelling);
        let basename = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
        let reads = self
            .languages
            .connections()
            .iter()
            .flat_map(|connection| connection.as_ref().project.manifest_names())
            .any(|manifest| <&str>::from(*manifest) == basename);
        if reads {
            ManifestReading::Read
        } else {
            ManifestReading::NotRead
        }
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        let mut seen: FxHashSet<UnknownName> = FxHashSet::default();
        let total: usize = self
            .languages
            .connections()
            .iter()
            .map(|connection| connection.as_ref().walk.unknown_reasons().len())
            .sum();
        let mut reasons: Vec<UnknownName> = Vec::with_capacity(total);
        for &reason in self
            .languages
            .connections()
            .iter()
            .flat_map(|connection| connection.as_ref().walk.unknown_reasons())
        {
            if seen.insert(reason) {
                reasons.push(reason);
            }
        }
        UnknownReasons(reasons)
    }
}

impl<L> LanguagePortServicePort for &L
where
    L: LanguagePortServicePort + ?Sized,
{
    type Instruments = L::Instruments;
    type Walk = L::Walk;
    type Project = L::Project;
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
        (**self).connections()
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        (**self).kind_vocabularies()
    }

    fn linked(&self) -> LinkedNames {
        (**self).linked()
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        out: ProjectOutput<'_>,
    ) -> Result<ProjectAnswer, LanguageError> {
        (**self).project(project, out)
    }

    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries {
        (**self).project_entries(project)
    }

    fn reads_manifest(&self, path: &FilePath) -> ManifestReading {
        (**self).reads_manifest(path)
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        (**self).unknown_reasons()
    }
}
