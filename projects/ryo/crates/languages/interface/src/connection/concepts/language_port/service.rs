//! Linked adapter implementation and factory for `LanguagePort`.
use super::constants::{OBSERVATION_RECEIPT_DIFFERS, TWO_LANGUAGES_UNLISTED};
use super::errors::LanguageError;
use super::interface::LanguagePortServicePort;
use super::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    ByteSlice, FilePath, ProjectDependency, ProjectDependencyState, ProjectEntries, ToolMessage,
};
use crate::connection::concepts::languages::interface::LanguagesServicePort;
use crate::connection::concepts::manifest::types::ProjectRequest;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::project_rows::interface::ProjectRowsServicePort;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::vocabulary::types::{LinkedName, LinkedNames, UnknownReasons};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use crate::connection::types::Coverage;
use crate::connection::types::LanguageConnection;
use crate::project::concepts::linked::interface::LinkedServicePort as _;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::terms::types::UnknownName;
use ryo_table::table::types::TableOrdinal;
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
        entries.0.sort();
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
        if wanted
            .iter()
            .any(|&relation| language.as_ref().project.coverage(relation) == Coverage::Answers)
        {
            ProjectDemand::Needed
        } else {
            ProjectDemand::Skipped
        }
    }

    /// Runs the per-language project loop and validates receipts and unlisted manifests before draining rows.
    fn run_project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        let mut buffered = ProjectFileRows::default();
        let mut verified_receipt = None;
        let mut refused = Vec::new();
        let mut unlisted: Vec<FilePath> = Vec::new();
        let mut consulted: Vec<ProjectDependency> = Vec::new();
        let mut notes_buf: Vec<ByteSlice<'_>> = Vec::new();

        for (index, language) in self.languages.connections().iter().enumerate() {
            let number = LanguageNumber::from(u32::try_from(index).map_err(|error| {
                LanguageError::Manifest {
                    reason: error.to_string().into(),
                }
            })?);
            if self.language_wants_project(number, project.wanted) == ProjectDemand::Skipped {
                continue;
            }
            fill_language_notes(project.notes, number, &mut notes_buf);
            let request = borrowed_project_request(project, &notes_buf);
            let mut resolved =
                match language
                    .as_ref()
                    .project
                    .project(&request, symbols, &mut buffered)
                {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        return Err(LanguageError::Manifest {
                            reason: ToolMessage::from(error.to_string()),
                        });
                    }
                };
            if resolved.observed_entries.as_slice() != request.observed_entries.as_ref() {
                return Err(LanguageError::Manifest {
                    reason: ToolMessage::from(OBSERVATION_RECEIPT_DIFFERS.to_owned()),
                });
            }
            // Reuse a verified answer. No provider runs when the requested relations are unsupported.
            verified_receipt = Some(resolved.observed_entries);
            consulted.extend(resolved.consulted);
            if !resolved.unlisted.is_empty() {
                resolved.unlisted.sort();
                resolved.unlisted.dedup();
                if !unlisted.is_empty() && unlisted != resolved.unlisted {
                    return Err(LanguageError::Manifest {
                        reason: ToolMessage::from(TWO_LANGUAGES_UNLISTED.to_owned()),
                    });
                }
                unlisted = resolved.unlisted;
            }
            refused.extend(resolved.refused.into_iter().map(|entry| RefusedManifest {
                language: language.as_ref().identity.name.clone(),
                path: entry.path,
                reason: entry.reason,
            }));
        }

        consulted.sort_by(|left, right| {
            let state_key = |state: ProjectDependencyState| match state {
                ProjectDependencyState::Missing => (0_u8, 0_u128),
                ProjectDependencyState::Present(digest) => (1_u8, u128::from(digest)),
            };
            left.path
                .cmp(&right.path)
                .then_with(|| state_key(left.state).cmp(&state_key(right.state)))
        });
        consulted.dedup();
        self.delivery.deliver(buffered, rows);

        Ok(ProjectAnswer {
            refused,
            unlisted,
            consulted,
            observed_entries: verified_receipt
                .unwrap_or_else(|| project.observed_entries.as_ref().to_vec()),
        })
    }
}
/// Populates `out` with borrowed per-file note slices authored by `number`, borrowing `&[]` for others.
fn fill_language_notes<'a>(
    notes: &'a [FileNote],
    number: LanguageNumber,
    out: &mut Vec<ByteSlice<'a>>,
) {
    out.clear();
    out.reserve(notes.len());
    for entry in notes {
        let slice = match entry {
            FileNote::Written {
                language,
                notes: written,
            } if *language == number => ByteSlice::from(written),
            FileNote::Written { .. } | FileNote::Unwritten => ByteSlice::from(&[][..]),
        };
        out.push(slice);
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
                    LinkedName::from(format!(
                        "{} {}",
                        connection.as_ref().identity.name.as_ref(),
                        connection.as_ref().identity.build.as_ref(),
                    ))
                })
                .collect(),
        )
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::Project));
        let outcome = self.run_project(project, symbols, rows);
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
        let mut collected = ProjectEntries::default();
        let mut notes_buf: Vec<ByteSlice<'_>> = Vec::new();
        for (index, language) in self.languages.connections().iter().enumerate() {
            let number = LanguageNumber::from(TableOrdinal::from_index(index).0);
            if self.language_wants_project(number, project.wanted) == ProjectDemand::Skipped {
                continue;
            }
            fill_language_notes(project.notes, number, &mut notes_buf);
            let request = borrowed_project_request(project, &notes_buf);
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
        let reads = self.languages.connections().iter().any(|connection| {
            connection
                .as_ref()
                .project
                .manifest_names()
                .iter()
                .any(|manifest| <&str>::from(*manifest) == basename)
        });
        if reads {
            ManifestReading::Read
        } else {
            ManifestReading::NotRead
        }
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        let mut reasons: Vec<UnknownName> = Vec::new();
        for &reason in self
            .languages
            .connections()
            .iter()
            .flat_map(|connection| connection.as_ref().walk.unknown_reasons())
        {
            if !reasons.contains(&reason) {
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
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        (**self).project(project, symbols, rows)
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
