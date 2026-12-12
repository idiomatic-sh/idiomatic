//! Replay and synthetic growth workloads for `project`.

use crate::language_capture::{
    FixtureManifest, LanguageFixture, check_operation_count, decode_capture,
};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    AbsenceCause, Bytes, Coverage, FileId, FilePath, GivenProjectInventory, LinkedProject,
    ManifestDispatcher, ManifestFile, ManifestInput, ManifestItem as _, ManifestRoute,
    ManifestText, ObservedEntries, ProjectEngine as _, ProjectEntries, ProjectError,
    ProjectFileRows, ProjectRequest, ProjectSearchScope, Relation, Repository, Resolved, RootPath,
    Rows as _, Symbols, WorkspaceMemberRow,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::hint::black_box;

use crate::linked_fake::{BenchProject, MANIFEST_NAMES, ProjectRowCounter, WorkspaceMembersReader};

/// Observed totals from one `ProjectReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProjectObserved {
    /// Total candidate entries returned by `project_entries` + `file_entries`.
    entries: u64,
    /// Total `workspace-member` rows emitted by `LinkedProject::project`.
    workspace_rows: u64,
    /// Total `package-dependency` rows emitted by `LinkedProject::project`.
    dep_rows: u64,
    /// Total per-file project rows drained via `ProjectFileRows::drain_into`.
    file_rows: u64,
    /// Total refused manifests reported by `LinkedProject::project`.
    refused: u64,
    /// Coverage checks passing on `LinkedProject`.
    coverage_ok: bool,
}

/// Owned backing storage for a borrowed `ProjectRequest<'_>` in benchmarks.
struct OwnedRequest {
    /// Repository root directory.
    root: RootPath,
    /// Repository source mode.
    repository: Repository,
    /// Declared search scope.
    search_scope: ProjectSearchScope,
    /// Host-supplied repository inventory.
    given_inventory: GivenProjectInventory,
    /// Observed candidate entries.
    observed_entries: ObservedEntries,
    /// Manifest files supplied to the project reader.
    manifests: Vec<ManifestFile>,
    /// Files listed in the run.
    files: Vec<FilePath>,
    /// Requested project relations.
    wanted: Vec<Relation>,
}

impl OwnedRequest {
    /// Append one nonadjacent duplicate to challenge candidate handling.
    fn repeat_first_manifest(&mut self) -> Result<(), ReplayError> {
        let Some(first) = self.manifests.first() else {
            return Err(ReplayError::new("missing project manifest"));
        };
        self.manifests.push(first.clone());
        Ok(())
    }

    /// Borrows this owned backing storage as a zero-clone `ProjectRequest<'_>`.
    fn as_request(&self) -> ProjectRequest<'_> {
        ProjectRequest {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            manifests: &self.manifests,
            files: &self.files,
            notes: &[],
            wanted: &self.wanted,
        }
    }
}

/// Prepared state for one `ProjectReplay` iteration.
pub(crate) struct ProjectPrepared<I>
where
    I: Instruments,
{
    /// Configured `LinkedProject` bound to the replay's measuring kit.
    engine: LinkedProject<BenchProject, I>,
    /// Pre-built repository project request storage.
    request: OwnedRequest,
    /// Number of manifests in the fixture.
    manifest_count: usize,
}

/// Builds an `OwnedRequest` from decoded corpus manifests and files.
fn build_request(manifests: &[FixtureManifest], files: &[FilePath]) -> OwnedRequest {
    OwnedRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: manifests
            .iter()
            .map(|manifest| ManifestFile {
                path: FilePath::from(manifest.path.clone()),
                text: ManifestText::from(String::new()),
            })
            .collect(),
        files: files.to_vec(),
        wanted: vec![Relation::WorkspaceMember, Relation::PackageDependency],
    }
}

/// Replay `ProjectUseCase` + `LinkedProject` manifest reads, entries, and `file_rows` across all four corpora.
pub(crate) struct ProjectReplay;

impl<I: Instruments> ReplayCase<I> for ProjectReplay {
    const OPERATION: OperationId = OperationId::new("language.project.resolve_manifests");
    type Prepared = ProjectPrepared<I>;
    type Expected = ProjectObserved;
    type Output<'a> = ProjectObserved;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: LanguageFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.manifests.len(),
        )?;
        let (entries, workspace_rows, dep_rows, file_rows, refused) = fixture.expected.project();
        let expected = ProjectObserved {
            entries,
            workspace_rows,
            dep_rows,
            file_rows,
            refused,
            coverage_ok: true,
        };
        let files: Vec<FilePath> = fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        let request = build_request(&fixture.manifests, &files);
        let manifest_count = fixture.manifests.len();
        let project = BenchProject {
            manifests: fixture.manifests,
        };
        // Check the item route independently of the measured SDK dispatch.
        let request_view = request.as_request();
        let resolved = project
            .resolve(&request_view)
            .map_err(|error| ReplayError::new(format!("{error:?}")))?;
        let input = ManifestInput {
            request: &request_view,
            derived: &resolved.derived,
        };
        let mut counter = ProjectRowCounter::default();
        ManifestRoute::<WorkspaceMembersReader, _, _, _>::emit(
            &ManifestDispatcher::new(Off),
            &WorkspaceMembersReader::READER,
            |item| {
                (item.read)(&Off, &input, &mut Symbols::default(), &mut counter);
            },
        );
        if counter.workspace_rows != workspace_rows {
            return Err(ReplayError::new(
                "workspace reader disagrees with captured member count",
            ));
        }
        let engine = LinkedProject::new(project, kit);
        Ok(Preparation {
            prepared: ProjectPrepared {
                engine,
                request,
                manifest_count,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let coverage_ok = state.engine.manifest_names() == MANIFEST_NAMES
            && state.engine.coverage(Relation::WorkspaceMember) == Coverage::Answers
            && state.engine.coverage(Relation::PackageDependency) == Coverage::Answers
            && state.engine.coverage(Relation::SourceDependency)
                == Coverage::Absent(AbsenceCause::NoManifests)
            && state.engine.coverage(Relation::Function) == Coverage::Elsewhere;

        let request = state.request.as_request();
        let mut entries = ProjectEntries::default();
        state.engine.project_entries(&request, &mut entries);
        let empty_bytes = Bytes::default();
        for idx in 0_usize..state.manifest_count {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            state
                .engine
                .file_entries(&request, file_id, &empty_bytes, &mut entries);
        }

        let mut symbols = Symbols::default();
        let mut sink = ProjectRowCounter::default();
        let refused = match state.engine.project(&request, &mut symbols, &mut sink) {
            Ok(resolved) => u64::try_from(resolved.refused.len()).unwrap_or(u64::MAX),
            Err(_) => u64::MAX,
        };

        let mut file_sink = ProjectRowCounter::default();
        assert_eq!(
            state.engine.per_file_support(),
            ryo_language::PerFileSupport::Supported,
            "bench project engine declares per-file support"
        );
        assert_eq!(
            state.engine.per_file_relations(),
            &[Relation::WorkspaceMember],
            "bench project engine declares WorkspaceMember per-file"
        );
        let observed_entries = ObservedEntries::default();
        let mut buffer = ProjectFileRows::new();
        for idx in 0_usize..state.manifest_count {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let _outcome = state.engine.file_rows(
                &request,
                file_id,
                &empty_bytes,
                &observed_entries,
                &mut symbols,
                &mut buffer,
            );
            buffer.drain_into(&mut file_sink);
        }

        ProjectObserved {
            entries: u64::try_from(entries.0.len()).unwrap_or(u64::MAX),
            workspace_rows: sink.workspace_rows,
            dep_rows: sink.dep_rows,
            file_rows: file_sink.workspace_rows,
            refused,
            coverage_ok,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "entries",
            (actual.entries == expected.entries)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project entries mismatch: expected {}, observed {}",
                        expected.entries, actual.entries
                    ))
                }),
        );
        checks.check(
            "workspace-rows",
            (actual.workspace_rows == expected.workspace_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project workspace_rows mismatch: expected {}, observed {}",
                        expected.workspace_rows, actual.workspace_rows
                    ))
                }),
        );
        checks.check(
            "dep-rows",
            (actual.dep_rows == expected.dep_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project dep_rows mismatch: expected {}, observed {}",
                        expected.dep_rows, actual.dep_rows
                    ))
                }),
        );
        checks.check(
            "file-rows",
            (actual.file_rows == expected.file_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project file_rows mismatch: expected {}, observed {}",
                        expected.file_rows, actual.file_rows
                    ))
                }),
        );
        checks.check(
            "refused",
            (actual.refused == expected.refused)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project refused mismatch: expected {}, observed {}",
                        expected.refused, actual.refused
                    ))
                }),
        );
        checks.check(
            "coverage",
            (actual.coverage_ok == expected.coverage_ok)
                .then_some(())
                .ok_or_else(|| ReplayError::new("project coverage checks differed")),
        );
    }
}

/// Divan growth workload timing `LinkedProject` manifest reads (`reads!`), entries, and `file_rows`
/// across `count` workspace manifests.
pub(crate) fn resolve_manifests(bencher: Bencher<'_, '_>, count: u32) {
    let manifest_count = usize::try_from(count).unwrap_or(usize::MAX);
    let mut manifests = Vec::with_capacity(manifest_count);
    let mut files = Vec::with_capacity(manifest_count);
    for idx in 0_u32..count {
        let path = format!("crates/pkg_{idx:04}/Cargo.toml");
        files.push(FilePath::from(path.clone()));
        manifests.push(FixtureManifest {
            path,
            workspace_file: idx,
            member_files: vec![idx, idx.saturating_add(1_u32)],
            dependencies: vec![format!("dep_{idx:04}"), "core_runtime".to_owned()],
            refused: false,
        });
    }
    let owned_request = build_request(&manifests, &files);
    let request = owned_request.as_request();
    let engine = LinkedProject::new(BenchProject { manifests }, Off);
    let empty_bytes = Bytes::default();
    let observed_entries = ObservedEntries::default();

    bencher.bench_local(|| {
        let mut entries = ProjectEntries::default();
        engine.project_entries(&request, &mut entries);
        let mut symbols = Symbols::default();
        let mut sink = ProjectRowCounter::default();
        let _resolved = engine.project(&request, &mut symbols, &mut sink);
        let mut file_sink = ProjectRowCounter::default();
        let mut buffer = ProjectFileRows::new();
        for idx in 0_u32..count {
            let file_id = FileId::from(idx);
            let _outcome = engine.file_rows(
                &request,
                file_id,
                &empty_bytes,
                &observed_entries,
                &mut symbols,
                &mut buffer,
            );
            buffer.drain_into(&mut file_sink);
        }
        let _observed = black_box((
            entries.0.len(),
            sink.workspace_rows,
            sink.dep_rows,
            file_sink.workspace_rows,
        ));
    });
}

use ryo_language::{EntryObservation, ObservedEntryState};
use ryo_replay::{ComponentKit, RecordingKit};

/// One per-file request into the measured linked project.
pub(crate) struct FileRowsReplay;

/// Prepared request with the worker-owned engine and output buffers.
pub(crate) struct PerFileInput {
    /// Production per-file dispatcher.
    engine: LinkedProject<BenchProject, ComponentKit>,
    /// Request storage backing borrowed inputs and observations.
    request: OwnedRequest,
    /// Existing symbol sink for typed output.
    symbols: Symbols,
    /// Per-file rows in the provider's emission order.
    rows: ProjectFileRows,
}

impl ReplayCase<RecordingKit> for FileRowsReplay {
    const OPERATION: OperationId = OperationId::new("language.project.file_rows");
    type Prepared = PerFileInput;
    type Expected = (ProjectFileRows, EntryObservation);
    type Output<'a> = (&'a ProjectFileRows, Result<Resolved, ProjectError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let fixture = decode_capture(capture)?;
        let files = fixture
            .files
            .into_iter()
            .map(|file| FilePath::from(file.path))
            .collect::<Vec<_>>();
        let mut request = build_request(&fixture.manifests, &files);
        let manifest = fixture
            .manifests
            .get(1)
            .ok_or_else(|| ReplayError::new("missing second manifest"))?;
        request.observed_entries = ObservedEntries::new(vec![EntryObservation {
            path: FilePath::from(manifest.path.clone()),
            state: ObservedEntryState::File,
        }]);
        let mut reference = str::from_utf8(capture.file("project-members.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines();
        let path = reference
            .next()
            .ok_or_else(|| ReplayError::new("missing reference path"))?;
        let observed = EntryObservation {
            path: FilePath::from(path.to_owned()),
            state: ObservedEntryState::File,
        };
        let mut rows = ProjectFileRows::new();
        let id = |text: &str| {
            text.parse::<u32>()
                .map(FileId::from)
                .map_err(|error| ReplayError::new(error.to_string()))
        };
        for row in reference {
            let (workspace, package) = row
                .split_once(' ')
                .ok_or_else(|| ReplayError::new("malformed member row"))?;
            rows.write(WorkspaceMemberRow {
                workspace: id(workspace)?,
                package: id(package)?,
            });
        }
        if rows == ProjectFileRows::new() {
            return Err(ReplayError::new("empty workspace reference"));
        }
        let engine = LinkedProject::new(
            BenchProject {
                manifests: fixture.manifests,
            },
            kit.at_point("language.project.file_rows"),
        );
        Ok(Preparation {
            prepared: PerFileInput {
                engine,
                request,
                symbols: Symbols::default(),
                rows: ProjectFileRows::new(),
            },
            expected: (rows, observed),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let request = state.request.as_request();
        let resolution = state.engine.file_rows(
            &request,
            FileId::from(1),
            &Bytes::default(),
            request.observed_entries,
            &mut state.symbols,
            &mut state.rows,
        );
        (&state.rows, resolution)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (rows, resolution) = actual;
        for (name, matched) in [
            ("workspace-members", rows == &expected.0),
            (
                "project-receipt",
                resolution.as_ref().is_ok_and(|out| {
                    out.observed_entries.as_slice() == std::slice::from_ref(&expected.1)
                }),
            ),
            (
                "resolution-effects",
                resolution.as_ref().is_ok_and(|out| {
                    out.refused.is_empty() && out.unlisted.is_empty() && out.consulted.is_empty()
                }),
            ),
        ] {
            checks.check(
                name,
                matched.then_some(()).ok_or_else(|| {
                    ReplayError::new(format!("{name} differs from the per-file reference"))
                }),
            );
        }
    }
}

use ryo_language::{LanguagePort as _, LanguagePortService, Languages, ProjectToRead};

/// Exercise entry collection on unsorted input with a nonadjacent duplicate.
pub(crate) struct EntriesReplay;
/// The linked reader, repository request and backing note slots.
pub(crate) struct EntryInput {
    /// Production language selection, ordering and deduplication.
    port: LanguagePortService<ComponentKit>,
    /// Owned manifest and file data.
    request: OwnedRequest,
    /// One note slot per file.
    notes: Vec<ryo_language::FileNote>,
}
impl ReplayCase<RecordingKit> for EntriesReplay {
    const OPERATION: OperationId = OperationId::new("language.project_entries");
    type Prepared = EntryInput;
    type Expected = Vec<FilePath>;
    type Output<'a> = ProjectEntries;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        EntryInput::prepare(Self::OPERATION, capture, &kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.port.project_entries(&state.borrowed())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "distinct-sorted-paths",
            (actual.0 == *expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("project entry inventory differs")),
        );
    }
}

/// Read the pinned lexical inventory independently of the decoded request.
fn expected_entries(capture: &Capture) -> Result<Vec<FilePath>, ReplayError> {
    let expected = str::from_utf8(capture.file("project-entries.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .map(|line| FilePath::from(line.to_owned()))
        .collect::<Vec<_>>();
    if expected.is_empty() {
        return Err(ReplayError::new("missing project entries"));
    }
    Ok(expected)
}

impl EntryInput {
    /// Select the port or candidate inventory within the same request.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: &RecordingKit,
    ) -> Result<Preparation<Self, Vec<FilePath>>, ReplayError> {
        check_operation_count(capture, operation, 1)?;
        let fixture = decode_capture(capture)?;
        let files = fixture
            .files
            .into_iter()
            .map(|file| FilePath::from(file.path))
            .collect::<Vec<_>>();
        let mut request = build_request(&fixture.manifests, &files);
        request.manifests.reverse();
        request.repeat_first_manifest()?;
        let kit = kit.at_point(operation.into());
        let connection = ryo_language::link!(
            "entries",walk:crate::connection_fake::ConnWalk,
            project:BenchProject{manifests:fixture.manifests},
            instruments:kit.clone(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let port = LanguagePortService::new(Languages(vec![connection]), kit);
        let expected = expected_entries(capture)?;
        let notes = vec![ryo_language::FileNote::Unwritten; files.len()];
        Ok(Preparation {
            prepared: EntryInput {
                port,
                request,
                notes,
            },
            expected,
        })
    }

    /// Borrow the captured manifest and file inventory for one port request.
    fn borrowed(&self) -> ProjectToRead<'_> {
        let request = &self.request;
        ProjectToRead {
            root: &request.root,
            repository: request.repository,
            search_scope: &request.search_scope,
            given_inventory: &request.given_inventory,
            observed_entries: &request.observed_entries,
            manifests: &request.manifests,
            files: &request.files,
            notes: &self.notes,
            wanted: &request.wanted,
        }
    }
}

/// The project port delivers a complete typed batch after receipt validation.
pub(crate) struct DeliveryReplay;
impl ReplayCase<RecordingKit> for DeliveryReplay {
    const OPERATION: OperationId = OperationId::new("language.project.delivery");
    type Prepared = (EntryInput, ProjectRowCounter, Symbols);
    type Expected = (Vec<FileId>, ryo_language::ProjectAnswer);
    type Output<'a> = (
        &'a ProjectRowCounter,
        Result<ryo_language::ProjectAnswer, ryo_language::LanguageError>,
    );
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let fixture = decode_capture(capture)?;
        let files = fixture
            .files
            .into_iter()
            .map(|file| FilePath::from(file.path))
            .collect::<Vec<_>>();
        let mut request = build_request(&fixture.manifests, &files);
        request.wanted = vec![Relation::AnalyzedSource];
        let manifest = fixture
            .manifests
            .get(1)
            .ok_or_else(|| ReplayError::new("missing second manifest"))?;
        request.observed_entries = ObservedEntries::new(vec![EntryObservation {
            path: FilePath::from(manifest.path.clone()),
            state: ObservedEntryState::File,
        }]);
        let kit = kit.at_point("language.project.delivery");
        let connection = ryo_language::link!(
            "delivery",walk:crate::connection_fake::ConnWalk,
            project:crate::connection_fake::ConnProject,
            instruments:kit.clone(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let port = LanguagePortService::new(Languages(vec![connection]), kit);
        let notes = vec![ryo_language::FileNote::Unwritten; files.len()];
        let mut reference = str::from_utf8(capture.file("project-delivery.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines();
        let path = reference
            .next()
            .ok_or_else(|| ReplayError::new("missing expected delivery receipt"))?;
        let answer = ryo_language::ProjectAnswer {
            observed_entries: vec![EntryObservation {
                path: FilePath::from(path.to_owned()),
                state: ObservedEntryState::File,
            }],
            ..Default::default()
        };
        let ids = reference
            .map(|line| {
                line.parse::<u32>()
                    .map(FileId::from)
                    .map_err(|error| ReplayError::new(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if ids.len() != files.len() || ids.is_empty() {
            return Err(ReplayError::new("source delivery length differs"));
        }
        let counter = ProjectRowCounter {
            sources: Vec::with_capacity(files.len()),
            ..Default::default()
        };
        Ok(Preparation {
            prepared: (
                EntryInput {
                    port,
                    request,
                    notes,
                },
                counter,
                Symbols::default(),
            ),
            expected: (ids, answer),
        })
    }
    fn run((input, sink, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        let result = input.port.project(&input.borrowed(), symbols, sink);
        (sink, result)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (rows, answer) = actual;
        for (name, matches) in [
            ("analyzed-sources", rows.sources == expected.0),
            (
                "no-extra-deliveries",
                !rows.unexpected && rows.workspace_rows == 0 && rows.dep_rows == 0,
            ),
            ("project-answer", answer.as_ref() == Ok(&expected.1)),
        ] {
            checks.check(
                name,
                matches.then_some(()).ok_or_else(|| {
                    ReplayError::new(format!("{name} differs from project delivery reference"))
                }),
            );
        }
    }
}

/// Isolate normalization of the candidate paths requested by the linked project.
pub(crate) struct CandidateReplay;
impl ReplayCase<RecordingKit> for CandidateReplay {
    const OPERATION: OperationId = OperationId::new("language.project.candidates");
    type Prepared = EntryInput;
    type Expected = Vec<FilePath>;
    type Output<'a> = ProjectEntries;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        EntryInput::prepare(Self::OPERATION, capture, &kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        EntriesReplay::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        EntriesReplay::verify(expected, actual, checks);
    }
}

/// One provider before the port normalizes its candidate paths.
pub(crate) struct AppendReplay;
/// Retain the real linked dispatch and an intentionally unsorted manifest inventory.
pub(crate) struct AppendInput {
    /// The provider and its selected worker instrument kit.
    engine: LinkedProject<BenchProject, ComponentKit>,
    /// Supplied manifest paths and the relations to resolve.
    request: OwnedRequest,
    /// A prior provider's output, outside this provider's measured count.
    entries: ProjectEntries,
}
impl ReplayCase<RecordingKit> for AppendReplay {
    const OPERATION: OperationId = OperationId::new("language.project.append");
    type Prepared = AppendInput;
    type Expected = Vec<FilePath>;
    type Output<'a> = ProjectEntries;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let fixture = decode_capture(capture)?;
        let mut request = build_request(&fixture.manifests, &[]);
        request
            .manifests
            .sort_by(|left, right| right.path.cmp(&left.path));
        request.repeat_first_manifest()?;
        let mut expected = expected_entries(capture)?;
        expected.reverse();
        expected.extend_from_within(..1);
        expected.insert(0, FilePath::from("kept".to_owned()));
        Ok(Preparation {
            prepared: AppendInput {
                engine: LinkedProject::new(
                    BenchProject {
                        manifests: fixture.manifests,
                    },
                    kit.at_point(Self::OPERATION.into()),
                ),
                request,
                entries: ProjectEntries(vec![FilePath::from("kept".to_owned())]),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .engine
            .project_entries(&state.request.as_request(), &mut state.entries);
        std::mem::take(&mut state.entries)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-provider-paths",
            (actual.0 == *expected).then_some(()).ok_or_else(|| {
                ReplayError::new("provider changed the prefix, path order or duplicates")
            }),
        );
    }
}
