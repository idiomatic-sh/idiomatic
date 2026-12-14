//! Replay and synthetic growth workloads for `project`.

use crate::language_capture::{
    FixtureManifest, LanguageFixture, check_operation_count, decode_capture,
};
use crate::project_requests::{OwnedRequest, build_request};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    AbsenceCause, Bytes, Coverage, FileId, FilePath, LanguagePort as _, LanguagePortService,
    Languages, LinkedProject, ManifestDispatcher, ManifestInput, ManifestItem as _, ManifestRoute,
    ObservedEntries, ProjectEngine as _, ProjectEntries, ProjectError, ProjectFileRows, Relation,
    Resolved, Rows as _, Symbols, WorkspaceMemberRow,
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

use ryo_language::author::concepts::project_context::factory;
use ryo_language::{EntryObservation, ObservedEntryState, ProjectContextServicePort as _};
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

/// Keep every member row and its manifest observation together.
#[derive(Eq, PartialEq)]
pub(crate) struct FileReceipt {
    /// Ordered workspace membership from the independent capture.
    rows: ProjectFileRows,
    /// Entry the project must have observed.
    observed: EntryObservation,
}

impl ryo_replay::Counterexample<FileRowsReplay> for FileReceipt {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.observed.state = match self.observed.state {
            ObservedEntryState::File => ObservedEntryState::Directory,
            ObservedEntryState::Directory
            | ObservedEntryState::Other
            | ObservedEntryState::Missing
            | ObservedEntryState::Unknown => ObservedEntryState::File,
        };
        Ok(())
    }
}

impl ReplayCase<RecordingKit> for FileRowsReplay {
    const OPERATION: OperationId = OperationId::new("language.project.file_rows");
    type Prepared = PerFileInput;
    type Expected = FileReceipt;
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
            expected: FileReceipt { rows, observed },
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
            ("workspace-members", rows == &expected.rows),
            (
                "project-receipt",
                resolution.as_ref().is_ok_and(|out| {
                    out.observed_entries.as_slice() == std::slice::from_ref(&expected.observed)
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
        state
            .port
            .project_entries(&state.request.as_project(&state.notes))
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

impl EntryInput {
    /// Select the port, demand lookup or candidate inventory within the same request.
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
            "entries",walk: crate::connection_fake::ConnFactory(kit.clone()),
            project:BenchProject{manifests:fixture.manifests},
            dictionaries: ryo_language::DictionaryFactory::new(kit.clone()),
            instruments:kit.clone(),
            register: &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let port = LanguagePortService::new(Languages(vec![connection]), kit);
        let expected = crate::file_roles::expected_entries(capture)?;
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
            "delivery",walk: crate::connection_fake::ConnFactory(kit.clone()),
            project:crate::connection_fake::ConnProject,
            dictionaries: ryo_language::DictionaryFactory::new(kit.clone()),
            instruments:kit.clone(),
            register: &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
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
        let result = input
            .port
            .project(&input.request.as_project(&input.notes), symbols, sink);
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

/// Select one nested step of the same registered project entry request.
pub(crate) struct CandidateReplay<const DEMAND: bool>;
impl<const DEMAND: bool> ReplayCase<RecordingKit> for CandidateReplay<DEMAND> {
    const OPERATION: OperationId = OperationId::new(if DEMAND {
        "language.project.manifest_demand"
    } else {
        "language.project.candidates"
    });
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
        let mut expected = crate::file_roles::expected_entries(capture)?;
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

impl ryo_replay::Counterexample<ProjectReplay> for ProjectObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<ProjectReplay>::change(&mut self.workspace_rows)
    }
}

impl ryo_replay::Counterexample<DeliveryReplay> for FileId {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = Self::from(u32::from(*self) ^ 1);
        Ok(())
    }
}

/// Challenge each entry-list verifier without changing its path count.
macro_rules! challenge_path {
    ($(@const $flag:ident: bool,)? $owner:ty) => {
        impl$(<const $flag: bool>)? ryo_replay::Counterexample<$owner> for FilePath {
            fn change(&mut self) -> Result<(), ReplayError> {
                let mut path = self.as_ref().to_owned();
                ryo_replay::Counterexample::<$owner>::change(&mut path)?;
                *self = Self::from(path);
                Ok(())
            }
        }
    };
}

challenge_path!(EntriesReplay);
challenge_path!(@const DEMAND: bool, CandidateReplay<DEMAND>);
challenge_path!(AppendReplay);

/// Read a handwritten request or its independent answer before timing the service.
fn text<'a>(capture: &'a Capture, file: &str) -> Result<&'a str, ReplayError> {
    str::from_utf8(capture.file(file)?).map_err(|error| ReplayError::new(error.to_string()))
}

/// Preserve input order until the host constructs its immutable batch.
fn observations(capture: &Capture) -> Result<ObservedEntries, ReplayError> {
    let mut entries = Vec::new();
    for line in text(capture, "entries.txt")?.lines() {
        let (path, state) = line
            .rsplit_once(' ')
            .filter(|(path, _)| !path.is_empty())
            .ok_or_else(|| ReplayError::new("expected a path and state"))?;
        let state = match state {
            "file" => ObservedEntryState::File,
            "directory" => ObservedEntryState::Directory,
            "other" => ObservedEntryState::Other,
            "missing" => ObservedEntryState::Missing,
            "unknown" => ObservedEntryState::Unknown,
            _ => return Err(ReplayError::new("invalid observation state")),
        };
        entries.push(EntryObservation {
            path: FilePath::from(path.to_owned()),
            state,
        });
    }
    Ok(ObservedEntries::new(entries))
}

/// Stable labels written in the independent answer files.
fn state_name(state: ObservedEntryState) -> &'static str {
    match state {
        ObservedEntryState::File => "File",
        ObservedEntryState::Directory => "Directory",
        ObservedEntryState::Other => "Other",
        ObservedEntryState::Missing => "Missing",
        ObservedEntryState::Unknown => "Unknown",
    }
}

/// The receipt must borrow the entire original slice, including equal paths in stable order.
pub(crate) struct ReceiptReplay;

impl ReplayCase<RecordingKit> for ReceiptReplay {
    const OPERATION: OperationId = OperationId::new("language.project_context.receipt");
    type Prepared = (ObservedEntries, ComponentKit);
    type Expected = String;
    type Output<'a> = Option<&'a [EntryObservation]>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let kit = kit.at_point("ryo_language::author::concepts::project_context::service::ProjectContextService.receipt");
        Ok(Preparation {
            prepared: (observations(capture)?, kit),
            expected: text(capture, "answer.txt")?.to_owned(),
        })
    }

    fn run((entries, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let context = factory::new(kit.clone());
        let receipt = context.receipt(entries);
        // Only the batch outlives the local service. Require identical address and length.
        let batch = entries.as_slice();
        std::ptr::eq(receipt, batch).then_some(batch)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-receipt",
            actual
                .ok_or_else(|| ReplayError::new("receipt did not borrow the whole batch"))
                .and_then(|entries| {
                    let mut answer = String::new();
                    for entry in entries {
                        use std::fmt::Write as _;
                        writeln!(
                            answer,
                            "{} {}",
                            entry.path.as_ref(),
                            state_name(entry.state)
                        )
                        .map_err(|error| ReplayError::new(error.to_string()))?;
                    }
                    (answer == *expected)
                        .then_some(())
                        .ok_or_else(|| ReplayError::new(format!("unexpected receipt {answer}")))
                }),
        );
    }
}

/// Look up one exact path in a batch with both unique and conflicting observations.
pub(crate) struct StateReplay;

impl ReplayCase<RecordingKit> for StateReplay {
    const OPERATION: OperationId = OperationId::new("language.project_context.state");
    type Prepared = (ObservedEntries, FilePath, ComponentKit);
    type Expected = String;
    type Output<'a> = ObservedEntryState;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let path = text(capture, "path.txt")?
            .strip_suffix('\n')
            .filter(|path| !path.is_empty() && !path.contains('\n'))
            .ok_or_else(|| ReplayError::new("expected one observation path"))?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::project_context::service::ProjectContextService.state",
        );
        Ok(Preparation {
            prepared: (observations(capture)?, FilePath::from(path.to_owned()), kit),
            expected: text(capture, "answer.txt")?.to_owned(),
        })
    }

    fn run((entries, path, kit): &mut Self::Prepared) -> Self::Output<'_> {
        factory::new(kit.clone()).state(entries, path)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "entry-state",
            (expected.strip_suffix('\n') == Some(state_name(actual)))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!("unexpected path state {}", state_name(actual)))
                }),
        );
    }
}
