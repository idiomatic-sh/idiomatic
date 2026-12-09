//! Linked adapter implementation and factory for `LanguagePort`.

use super::constants::{OBSERVATION_RECEIPT_DIFFERS, TWO_LANGUAGES_UNLISTED};
use super::errors::LanguageError;
use super::interface::LanguagePort;
use super::types::{
    FileNote, LanguageLinkedAdapter, LanguageNumber, LanguageNumberStorage, ManifestReading,
    ProjectAnswer, ProjectToRead, RefusedManifest, wrap_language_number,
};
use crate::author::concepts::project_context::interface::ProjectContext as _;
use crate::author::concepts::project_context::service::ProjectContextService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, FilePath, ProjectDependency, ProjectDependencyState, ProjectEntries, ToolMessage,
};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::types::ProjectRequest;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::vocabulary::types::{LinkedName, LinkedNames, UnknownReasons};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{
    FieldWord, FixedName, KindVocabularies, KindVocabulary, KindWord, RowWriter, UnknownName,
};

/// Four little-endian bytes encoding a 32-bit language index.
type LeWordBytes = [u8; 4];

impl LanguageNumber {
    /// Constructs a `LanguageNumber` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded language number drops the index"]
    pub const fn from_le_bytes(bytes: LeWordBytes) -> Self {
        wrap_language_number(LanguageNumberStorage(u32::from_le_bytes(bytes)))
    }
}

/// Builds the `LanguagePort` adapter over the linked languages and measuring kit.
#[must_use = "discarding the linked adapter drops the configured language port"]
// ignore: idiomatic.arch/no-collaborator-params - outbound/language/api.txt mandates pub fn linked<I: Instruments>(Languages, I) -> impl LanguagePort in connection::concepts::language_port::service
pub fn linked<I>(languages: Languages, instruments: I) -> impl LanguagePort
where
    I: Instruments,
{
    LanguageLinkedAdapter {
        languages,
        instruments,
    }
}

/// Builds a per-language `ProjectRequest` containing only notes authored by `number`.
fn project_request(project: &ProjectToRead<'_>, number: LanguageNumber) -> ProjectRequest {
    ProjectRequest {
        root: project.root.clone(),
        repository: project.repository,
        search_scope: project.search_scope.clone(),
        given_inventory: project.given_inventory.clone(),
        observed_entries: project.observed_entries.clone(),
        manifests: project.manifests.to_vec(),
        files: project.files.to_vec(),
        notes: project
            .notes
            .iter()
            .map(|entry| match entry {
                FileNote::Written { language, notes } if *language == number => notes.clone(),
                FileNote::Written { .. } | FileNote::Unwritten => Bytes::default(),
            })
            .collect(),
        wanted: project.wanted.to_vec(),
    }
}

/// Runs the per-language project loop and validates receipts and unlisted manifests before draining rows.
fn run_project<I>(
    adapter: &LanguageLinkedAdapter<I>,
    project: &ProjectToRead<'_>,
    symbols: &mut Symbols,
    rows: &mut (impl RowWriter + ?Sized),
) -> Result<ProjectAnswer, LanguageError> {
    let mut buffered = ProjectFileRows::new();
    let mut refused = Vec::new();
    let mut unlisted: Vec<FilePath> = Vec::new();
    let mut consulted: Vec<ProjectDependency> = Vec::new();

    for (index, language) in adapter.languages.0.iter().enumerate() {
        let number = LanguageNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
        let request = project_request(project, number);
        let mut resolved = match language.project().project(&request, symbols, &mut buffered) {
            Ok(resolved) => resolved,
            Err(error) => {
                return Err(LanguageError::Manifest {
                    reason: ToolMessage::from(error.to_string()),
                });
            }
        };
        if resolved.observed_entries.as_slice()
            != ProjectContextService.entries(&request.observed_entries)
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
    buffered.drain_into_writer(rows);

    Ok(ProjectAnswer {
        refused,
        unlisted,
        consulted,
        observed_entries: ProjectContextService.receipt(project.observed_entries),
    })
}

impl<I> LanguagePort for LanguageLinkedAdapter<I>
where
    I: Instruments,
{
    fn connections(&self) -> &[LanguageConnection] {
        &self.languages.0
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(
            self.languages
                .0
                .iter()
                .map(|connection| {
                    let names = connection.walk().vocabulary();
                    KindVocabulary {
                        language: connection.name().clone(),
                        kinds: names
                            .kinds
                            .0
                            .into_iter()
                            .map(|name| KindWord::from(<&str>::from(name).to_owned()))
                            .collect(),
                        fields: names
                            .fields
                            .0
                            .into_iter()
                            .map(|name| FieldWord::from(<&str>::from(name).to_owned()))
                            .collect(),
                        fixed: names
                            .fixed
                            .0
                            .into_iter()
                            .map(|name| FixedName::from(<&str>::from(name).to_owned()))
                            .collect(),
                    }
                })
                .collect(),
        )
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
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::Project));
        let outcome = run_project(self, project, symbols, rows);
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
        for (index, language) in self.languages.0.iter().enumerate() {
            let number = LanguageNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            let request = project_request(project, number);
            language.project().project_entries(&request, &mut collected);
        }
        collected.0.sort();
        collected.0.dedup();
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
    fn connections(&self) -> &[LanguageConnection] {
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
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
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
