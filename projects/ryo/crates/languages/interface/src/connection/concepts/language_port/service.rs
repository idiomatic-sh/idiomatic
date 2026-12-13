//! Linked adapter implementation and factory for `LanguagePort`.

use super::constants::{OBSERVATION_RECEIPT_DIFFERS, TWO_LANGUAGES_UNLISTED};
use super::errors::LanguageError;
use super::interface::LanguagePort;
use super::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
use crate::author::concepts::project_context::interface::{CandidateInventory, ProjectContext};
use crate::author::concepts::project_context::service::{
    CandidateInventoryService, ProjectContextService,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    ByteSlice, FilePath, ProjectDependency, ProjectDependencyState, ProjectEntries, ToolMessage,
};
use crate::connection::concepts::language_connection::interface::Connected as _;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::languages::interface::LinkedVocabularies;
use crate::connection::concepts::languages::service::LanguagesService;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::types::ProjectRequest;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::project_rows::interface::ProjectDelivery;
use crate::connection::concepts::project_rows::service::ProjectRowsService;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::vocabulary::service::VocabularyService;
use crate::connection::concepts::vocabulary::types::{LinkedName, LinkedNames, UnknownReasons};
use crate::connection::types::Coverage;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{KindVocabularies, RowWriter, UnknownName};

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
pub struct LanguagePortService<
    I,
    C = ProjectContextService,
    A = CandidateInventoryService<I>,
    D = ProjectRowsService<I>,
    V = LanguagesService<I, VocabularyService<I>>,
> {
    /// Ordered linked languages.
    languages: Languages<I>,
    /// Resolve observation receipts and validate their order.
    context: C,
    /// Collect the distinct paths requested across providers.
    candidates: A,
    /// Publish rows once all receipts agree.
    delivery: D,
    /// Export ordered grammar vocabularies.
    vocabularies: V,
    /// Measuring adapter injected by the edge.
    instruments: I,
}

impl<I, C, A, D, V> LanguagePortService<I, C, A, D, V>
where
    I: Instruments,
    C: ProjectContext + Send + Sync,
    A: CandidateInventory,
    D: ProjectDelivery,
    V: LinkedVocabularies<I>,
{
    /// Builds the `LanguagePort` service over the linked languages and measuring kit.
    #[must_use = "discarding the service drops the configured language port"]
    pub const fn new(
        languages: Languages<I>,
        context: C,
        candidates: A,
        delivery: D,
        vocabularies: V,
        instruments: I,
    ) -> Self {
        Self {
            languages,
            context,
            candidates,
            delivery,
            vocabularies,
            instruments,
        }
    }
    /// Runs the per-language project loop and validates receipts and unlisted manifests before draining rows.
    fn run_project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        rows: &mut (impl RowWriter + ?Sized),
    ) -> Result<ProjectAnswer, LanguageError> {
        let mut buffered = ProjectFileRows::new();
        let mut refused = Vec::new();
        let mut unlisted: Vec<FilePath> = Vec::new();
        let mut consulted: Vec<ProjectDependency> = Vec::new();
        let mut notes_buf: Vec<ByteSlice<'_>> = Vec::new();

        for (index, language) in self.languages.0.iter().enumerate() {
            if language_wants_project(language, project.wanted) == ProjectDemand::Skipped {
                continue;
            }
            let number = LanguageNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            fill_language_notes(project.notes, number, &mut notes_buf);
            let request = borrowed_project_request(project, &notes_buf);
            let mut resolved = match language.project().project(&request, symbols, &mut buffered) {
                Ok(resolved) => resolved,
                Err(error) => {
                    return Err(LanguageError::Manifest {
                        reason: ToolMessage::from(error.to_string()),
                    });
                }
            };
            if resolved.observed_entries.as_slice()
                != self.context.entries(request.observed_entries)
            {
                return Err(LanguageError::Manifest {
                    reason: ToolMessage::from(OBSERVATION_RECEIPT_DIFFERS.to_owned()),
                });
            }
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
                language: language.name().clone(),
                path: entry.path,
                reason: entry.reason,
            }));
        }

        consulted.sort_by(|left, right| {
            let state_key = |state: ProjectDependencyState| match state {
                ProjectDependencyState::Missing => (0_u8, 0_u128),
                ProjectDependencyState::Present(fingerprint) => (1_u8, u128::from(fingerprint)),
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
            observed_entries: self.context.receipt(project.observed_entries),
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
            } if *language == number => written.as_slice(),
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

/// Reports whether `language` declares support for at least one relation in `wanted`.
fn language_wants_project(
    language: &LanguageConnection<impl Instruments>,
    wanted: &[ryo_relations::Relation],
) -> ProjectDemand {
    if wanted
        .iter()
        .any(|&relation| language.project().coverage(relation) == Coverage::Answers)
    {
        ProjectDemand::Needed
    } else {
        ProjectDemand::Skipped
    }
}

impl<I, C, A, D, V> LanguagePort for LanguagePortService<I, C, A, D, V>
where
    I: Instruments,
    C: ProjectContext + Send + Sync,
    A: CandidateInventory,
    D: ProjectDelivery,
    V: LinkedVocabularies<I>,
{
    type Instruments = I;
    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
        &self.languages.0
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        self.vocabularies.collect(&self.languages)
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(
            self.languages
                .0
                .iter()
                .map(|connection| {
                    LinkedName::from(format!(
                        "{} {}",
                        connection.name().as_ref(),
                        connection.build().as_ref(),
                    ))
                })
                .collect(),
        )
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        rows: &mut dyn RowWriter,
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
        for (index, language) in self.languages.0.iter().enumerate() {
            if language_wants_project(language, project.wanted) == ProjectDemand::Skipped {
                continue;
            }
            let number = LanguageNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            fill_language_notes(project.notes, number, &mut notes_buf);
            let request = borrowed_project_request(project, &notes_buf);
            language.project().project_entries(&request, &mut collected);
        }
        self.candidates.normalize(&mut collected);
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
        let file_name = std::path::Path::new(spelling)
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or(spelling);
        let basename = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
        let reads = self.languages.0.iter().any(|connection| {
            connection
                .project()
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
            .0
            .iter()
            .flat_map(|connection| connection.walk().unknown_reasons())
        {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        UnknownReasons(reasons)
    }
}

impl<L> LanguagePort for &L
where
    L: LanguagePort + ?Sized,
{
    type Instruments = L::Instruments;
    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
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
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        rows: &mut dyn RowWriter,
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
