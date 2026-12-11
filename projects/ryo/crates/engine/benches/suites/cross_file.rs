//! Replay and synthetic growth workloads for [`ryo_engine::CrossFileService`].

use super::scan::carry_files_into_handovers;
use crate::corpus::{FixtureFile, check_all, check_ops, decode_capture, synthetic_file};
use crate::fake_store::Store;
use crate::programs::build_engine_programs;
use crate::screening::build_run_service;
use crate::walk::{EmptyHost, UNDECLARED_SCOPE};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_engine::{
    BindingLayout, BindingPlace, ClosedPopulations, ClosedRule, CrossFile as _, CrossFileEnv,
    CrossFileParts, CrossFileRequest, CrossFileRun, CrossFileService, FileBytes, Handover,
    Handovers, MissingContribution, ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot,
    RequestFile, RequestPlace, RowKeeping, RuleAnswer, ScanBinding, SerialSpread, UnboundedBudget,
};
use ryo_language::{
    EntryObservation, FilePath, FileProject, GivenProjectInventory, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntries, ObservedEntryState,
    ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead, RootPath, SourcePath,
    SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RuleOrdinal, RunService, StopsService,
};
use ryo_plan::BindingSlice;
use ryo_programs::Programs;
use ryo_relations::workspace_member::WorkspaceMemberRow;
use ryo_relations::{
    CatalogService, DescriptionService, FileId, KindVocabularies, RowWriter, Rows,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::{Count, StoredRead as _};
use ryo_tree::LocateService;
use std::hint::black_box;
use std::marker::PhantomData;
use std::path::Path;

/// Worker store type used by cross-file benchmarks.
type BenchStore = Store;
/// Shared store factory type used by cross-file benchmarks.
type BenchStores = Store;
/// Concrete operator graph runner type used by cross-file benchmarks.
type BenchRunner = RunService<KernelsService<CompareService<Off>, Off>, StopsService<Off>, Off>;

/// Corpus-backed [`LanguagePort`] emitting `WorkspaceMemberRow`s from manifest inventories.
struct BenchLanguagePort(Vec<(u32, u32)>);
impl LanguagePort for BenchLanguagePort {
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }
    fn project(
        &self,
        project: &ProjectToRead<'_>,
        _: &mut Symbols,
        rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        let limit = u32::try_from(project.files.len()).unwrap_or(u32::MAX);
        for &(ws, member) in &self.0 {
            if ws < limit && member < limit {
                Rows::<WorkspaceMemberRow>::write(
                    rows,
                    WorkspaceMemberRow {
                        workspace: FileId::from(ws),
                        package: FileId::from(member),
                    },
                );
            }
        }
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: project.observed_entries.as_slice().to_vec(),
        })
    }
    fn project_entries(&self, _: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }
    fn reads_manifest(&self, _: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// [`MissingContribution`] and [`FileProject`] doubles for cross-file runs.
struct BenchMissing;
impl MissingContribution for BenchMissing {
    fn missing_contribution(&self, _: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing {}", path.as_ref()))
    }
}
impl FileProject for BenchMissing {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }
    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect(),
        )
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &UNDECLARED_SCOPE
    }
}

impl ryo_engine::CrossFileSource for BenchMissing {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ryo_engine::ProjectSource {
        ryo_engine::ProjectSource::Unavailable
    }
}

/// Production [`CrossFileEnv`] wired over measuring adapter `I`.
struct BenchCrossFileEnv<I>(PhantomData<I>);
impl<I> CrossFileEnv for BenchCrossFileEnv<I>
where
    I: Instruments + Clone,
{
    type Language = BenchLanguagePort;
    type Stores = BenchStores;
    type Host = EmptyHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Run = BenchRunner;
    type Locate = LocateService<Off>;
    type Spread = SerialSpread<I>;
    type Budget = UnboundedBudget<I>;
    type Missing = BenchMissing;
    type Instruments = I;
}

/// Observed totals `(rules, joined_rows, dependencies, reach_whole)` from one [`CrossFileReplay`] run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CrossFileObserved([u64; 4]);

/// Prepared state `(service, programs, present_word, files, inventory)` for `CrossFileReplay`.
pub(crate) struct CrossFilePrepared<I>(
    CrossFileService<BenchCrossFileEnv<I>>,
    Programs,
    String,
    Vec<FixtureFile>,
    Vec<FilePath>,
)
where
    I: Instruments + Clone;

/// Builds a [`CrossFilePrepared`] harness from decoded corpus files, memberships, and kit.
fn build_cross_file_state<I>(
    present: &str,
    files: Vec<FixtureFile>,
    memberships: Vec<(u32, u32)>,
    kit: I,
) -> CrossFilePrepared<I>
where
    I: Instruments + Clone,
{
    let programs = build_engine_programs(present);
    let inv: Vec<_> = files
        .iter()
        .map(|file| FilePath::from(file.path.clone()))
        .collect();
    let svc = CrossFileService::new(CrossFileParts {
        language: BenchLanguagePort(memberships),
        stores: Store::default(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        run: build_run_service(),
        locate: LocateService::new(Off),
        spread: SerialSpread::new(kit.clone()),
        budget: UnboundedBudget::new(kit.clone()),
        missing: BenchMissing,
        instruments: kit,
    });
    CrossFilePrepared(svc, programs, present.to_owned(), files, inv)
}

/// Executes `project_population`, multi-worker `receive`, and two-request `cross_file`.
fn run_cross_file_pass<I>(
    state: &CrossFilePrepared<I>,
    mut handovers: Vec<Handover<BenchStore>>,
) -> CrossFileObserved
where
    I: Instruments + Clone,
{
    let (root, given, observe) = (
        RootPath::from("/repo".to_owned()),
        GivenProjectInventory::default(),
        BenchMissing,
    );
    let mk_in = || ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &state.4,
        scope: &UNDECLARED_SCOPE,
        given_inventory: &given,
        observe: &observe,
    };
    let pop = state
        .0
        .project_population(&state.1, &[RuleOrdinal::from(2)], mk_in());
    let reach = u64::from(pop.per_file(RuleOrdinal::from(2)) == ProjectReach::WholeProject);
    for handover in &mut handovers {
        state.0.receive(handover);
    }
    let bindings = [ScanBinding {
        load: Count::from(0),
        rule: RuleOrdinal::from(2),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }];
    let closed = [ClosedRule {
        binding: BindingPlace(Count::from(0)),
        rule: RuleOrdinal::from(2),
        rows: RowKeeping::OnePerKey,
    }];
    let req_files: Vec<_> = state
        .3
        .iter()
        .enumerate()
        .map(|(idx, file)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            path: SourcePath::from(file.path.as_str()),
            bytes: FileBytes::from(file.source.as_slice()),
        })
        .collect();
    let mk_req = |req_id: u32| CrossFileRequest::<EmptyHost, BenchMissing> {
        programs: &state.1,
        request: RequestPlace::from(req_id),
        inputs: mk_in(),
        rules: &closed,
        inventory_files: &req_files,
        files: &req_files,
        hosted: &[],
    };
    let (requests, mut retained) = ([mk_req(0), mk_req(1)], ClosedPopulations::new());
    let run = CrossFileRun {
        requests: &requests,
        bindings: &bindings,
        registered_work: Count::from(2),
    };
    let Ok(answers) = state.0.cross_file(run, Handovers(handovers), &mut retained) else {
        return CrossFileObserved::default();
    };
    let joined: u64 = answers
        .rules
        .iter()
        .map(|entry| match &entry.answer {
            RuleAnswer::Rows { rows, .. } => u64::try_from(usize::from(rows.rows())).unwrap_or(0),
            RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => 0,
        })
        .sum();
    CrossFileObserved([
        u64::try_from(answers.rules.len()).unwrap_or(u64::MAX),
        joined,
        u64::try_from(answers.dependencies.len()).unwrap_or(u64::MAX),
        reach,
    ])
}

/// Replay `CrossFileService` (`project_population`, `receive`, `cross_file`) across the four corpora.
pub(crate) struct CrossFileReplay;
impl<I> ReplayCase<I> for CrossFileReplay
where
    I: Instruments + Clone,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.receive_and_evaluate");
    type Prepared = CrossFilePrepared<I>;
    type Expected = CrossFileObserved;
    type Output<'a>
        = CrossFileObserved
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_ops(capture, <Self as ReplayCase<I>>::OPERATION, 2)?;
        let exp = fixture.expected;
        Ok(Preparation {
            prepared: build_cross_file_state(
                &fixture.present_word,
                fixture.files,
                fixture.memberships,
                kit,
            ),
            expected: CrossFileObserved([exp[12], exp[13], exp[14], exp[15]]),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        carry_files_into_handovers(&state.2, &state.3, &state.1).map_or_else(
            |_| CrossFileObserved::default(),
            |handovers| run_cross_file_pass(state, handovers),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        const NAMES: [&str; 4] = [
            "cross-file-rules",
            "cross-file-joined-rows",
            "cross-file-dependencies",
            "cross-file-reach-whole",
        ];
        check_all(checks, &NAMES, &expected.0, &actual.0);
    }
}

/// Divan growth workload timing `CrossFileService` handover receipt and joined cross-file evaluation.
pub(crate) fn receive_and_evaluate(bencher: Bencher<'_, '_>, count: u32) {
    let files: Vec<FixtureFile> = (0_u32..count)
        .map(|idx| synthetic_file(idx, "target"))
        .collect();
    let memberships: Vec<(u32, u32)> = (0_u32..count).map(|idx| (0_u32, idx)).collect();
    let state = build_cross_file_state("target", files, memberships, Off);
    bencher.bench_local(|| {
        if let Ok(handovers) = carry_files_into_handovers(&state.2, &state.3, &state.1) {
            let _observed = black_box(run_cross_file_pass(&state, handovers));
        }
    });
}
