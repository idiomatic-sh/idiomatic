//! End-to-end unit tests for `ScanService`, `ScanWorkers`, `WorkerState`, and `Scan::visit_file`.

#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;

use crate::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, EnabledRule,
    EnabledRules, ExecutablePermission, FactAccess, FileAnswers, FileBytes, FileLanguage, FileLend,
    FileRead, FileRefusal, FileTablesRequest, HostTables, JobRules, ManifestRole, ProjectFileRead,
    ProjectNotes, ProjectTables, RequestPlace, RowKeeping, Scan as _, ScanBinding, ScanEnv,
    ScanError, ScanFile, ScanInputs, ScanLoad, ScanParts, ScanResult, ScanScratch, ScanService,
    ScanTarget, ScanWorkers as _, Screen, ScreenFile, ScreenRequirements, ScreenScratch,
    ScreenTarget, ScreenedFile, ScreeningPass, Screens, SelectionNumber, SyntaxGate, Verdict,
    WholeFileOpeners, WholeFileWorker, WitnessAvailability, WorkerFile, WorkerState as _,
};
use fake_store::{Store, TestTable};
use instrumentation::Off;
use ryo_language::{
    Bytes, FilePath, FileProject, LanguageNaming, LanguageNumber, ManifestText, NoteRequest,
    NumberedConsumer, ObservedEntries, ObservedEntryState, ProjectSearchScope, RootPath,
    SourcePath, SymbolTableService, Symbols, TypedReader, VisitRequest, WalkError,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorCatalogService, OperatorFault, PlanInputs, PlanNodeId,
    PreparedProgram, Resources, RuleOrdinal, Run,
};
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{
    Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, Programs, RuleReads,
};
use ryo_relations::{CatalogService, FileId, Relation, TermsService};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{ColumnNumber, Count, Shape, TableError, TableFill, WorkerShare};
use ryo_tree::{FileTree, LocateService};
use std::collections::BTreeMap;
use std::path::Path;

type TestStore = Store;

const UNDECLARED: ProjectSearchScope = ProjectSearchScope::Undeclared;

#[derive(Clone, Copy, Default)]
struct TestStub(bool, usize);

impl HostTables for TestStub {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W, K>(
        &self,
        _: HostedNumber,
        _: &mut Dictionary<K>,
        _: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
        K: instrumentation::Instruments,
    {
        Ok(())
    }
}

impl<K: instrumentation::Instruments> ProjectTables<K> for TestStub {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary<K>,
        _: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W, K>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        if self.0 {
            Err(FileRefusal::OverBudget)
        } else {
            Ok(ProjectFileRead::default())
        }
    }
}
impl FileProject for TestStub {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &UNDECLARED
    }
}
impl Screen for TestStub {
    fn prepare_screens(
        &self,
        _: &Programs,
        _: &ScreenRequirements,
        _: &BoundPrograms,
        _: &[RuleOrdinal],
        _: ScreenTarget<'_>,
        _: &mut impl Intern,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _: &Screens,
        _: &[BindingNumber],
        _: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
    fn checks<F>(
        &self,
        _: &Screens,
        _: &[BindingNumber],
        _: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
}
impl ScreeningPass<TestStore, LocateService<Off>, Self, Self, Off> for TestStub {
    fn pass<O, F>(
        &self,
        _: &ScanFile<'_, Self, O>,
        _: FileLend<'_, '_, F, Off>,
        _: &mut ScanScratch<'_, TestStore, LocateService<Off>, Self, (), Off>,
    ) -> ScreenedFile
    where
        O: FileProject,
        F: FactAccess<Off>,
    {
        ScreenedFile::new(Vec::new())
    }
}
impl Bind for TestStub {
    fn bind(&self, _: &Programs, request: BindRequest<'_>, _: &mut impl Intern) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|rule| BindEntry {
                rule: rule.rule,
                binding: rule.binding,
                result: Ok(BoundRule {
                    cut: RuleCut::FileLocal,
                    emit: BoundEmit {
                        node: PlanNodeId::from(0_u32),
                        subject: ColumnNumber::from(0_u32),
                        key: Box::new([]),
                    },
                    reads: RuleReads {
                        filled: Box::new([]),
                        declared: Box::new([]),
                        tree: Box::new([]),
                        hosted: Box::new([]),
                    },
                    crossings: Box::new([]),
                }),
            })
            .collect();
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}
impl Run<TestStore> for TestStub {
    fn run<K>(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore, Instruments = K>,
        _: &mut impl Resources<Instruments = K>,
    ) -> Result<(), OperatorFault>
    where
        K: instrumentation::Instruments,
    {
        Ok(())
    }
    fn as_of_excluding<K>(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &[ryo_table::CellWord],
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore, Instruments = K>,
        _: &mut impl Resources<Instruments = K>,
    ) -> Result<(), OperatorFault>
    where
        K: instrumentation::Instruments,
    {
        Ok(())
    }
}
impl TypedReader for TestStub {
    type Instruments = Off;
    fn visit(
        &mut self,
        _: VisitRequest<'_>,
        _: &mut FileTree<Off>,
        _: &mut Symbols,
        _: &mut impl NumberedConsumer<Instruments = Off>,
    ) -> Result<(), WalkError> {
        if self.0 {
            std::panic::resume_unwind(Box::new(()));
        }
        Ok(())
    }
}
struct StubWorker<'s>(&'s ScanService<TestStub>);
impl WholeFileWorker<TestStore, LocateService<Off>, TestStub, TestStub> for StubWorker<'_> {
    type Instruments = Off;
    fn scan<O>(
        &mut self,
        file: WorkerFile<'_, '_, TestStore, LocateService<Off>, TestStub, TestStub, O, Off>,
    ) -> ScanResult
    where
        O: FileProject,
    {
        let mut reader = TestStub(true, 0_usize);
        self.0.visit_file(file, &mut reader)
    }
}
impl WholeFileOpeners<TestStore, LocateService<Off>, TestStub, TestStub, ScanService<TestStub>>
    for TestStub
{
    type Instruments = Off;
    type Worker<'s> = StubWorker<'s>;
    fn open<'s>(&'s self, _: LanguageNumber, scan: &'s ScanService<Self>) -> Self::Worker<'s> {
        StubWorker(scan)
    }
}
impl<K: instrumentation::Instruments> CrossFileSink<TestStore, K> for TestStub {
    fn carry<'t>(
        &mut self,
        _: CarrySource<'_, K>,
        _: &mut FileBuffers<TestStore>,
        _: FileId,
        _: impl IntoIterator<Item = CarryTable<'t, TestTable>>,
    ) -> Result<(), TableError>
    where
        TestTable: 't,
    {
        Ok(())
    }
    fn frontier(&mut self, _: FileId, _: BindingPlace, _: RequestPlace, _: CutFrontier<'_>) {}
    fn notes(&mut self, _: FileId, _: LanguageNumber, _: Bytes) {}
    fn manifest(&mut self, _: FileId, _: ManifestText) {
        self.1 += 1_usize;
    }
}
impl ScanEnv for TestStub {
    type Trees = ryo_tree::FileTreeFactory<Off>;
    type Dictionaries = ryo_symbols::DictionaryFactory<Off>;
    type Host = Self;
    type Project = Self;
    type Openers = Self;
    type Stores = Store;
    type ScreeningPass = Self;
    type Run = Self;
    type Bind = Self;
    type PrepareScreens = Self;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Locate = LocateService<Off>;
    type Instruments = Off;
}

fn make_service_and_programs() -> (ScanService<TestStub>, Programs) {
    let stub = TestStub::default();
    let stores = Store::default();
    let locate = LocateService::new(Off);
    let service = ScanService::new(ScanParts {
        pass: stub,
        run: stub,
        stores,
        bind: stub,
        prepare_screens: stub,
        locate,
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        openers: stub,
        dictionaries: ryo_symbols::DictionaryFactory::new(Off),
        trees: ryo_tree::FileTreeFactory::new(Off),
        instruments: Off,
    });
    let mut dict = ryo_symbols::Dictionaries::layer(
        &ryo_symbols::DictionaryFactory::new(Off),
        &FrozenDictionary::default(),
    );
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let frozen = ryo_symbols::intern::service::freeze(dict);
    (
        service,
        ryo_programs::programs(frozen, absent, Vec::new(), Vec::new()),
    )
}

#[test]
fn scan_opens_only_demanded_language_groups_and_handles_layout_faults() {
    let (service, programs) = make_service_and_programs();
    let reqs = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::Selected(Count::from(0_usize)),
        given: Box::new([]),
    }];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [
        ScanTarget {
            language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            bindings: &places,
        },
        ScanTarget {
            language: FileLanguage::Unclaimed,
            bindings: &places,
        },
    ];
    let (hosts, paths) = ([], [SourcePath::from("project.manifest")]);
    let shared = service.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &paths,
        hosted: &hosts,
    });
    let mut scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    assert_eq!(
        scratch.open_counters().requirement_bindings,
        Count::from(2_usize)
    );
    let (observe, root, empty_projects) = (
        TestStub(false, 0_usize),
        RootPath::from("/repo".to_owned()),
        [],
    );
    let (mut findings, mut sink) = (FileAnswers::default(), TestStub(false, 0_usize));
    let mut file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("project.manifest"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"manifest=1"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &empty_projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let r1 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    r1.status.expect("no work");
    assert!(scratch.core_mut().expect("worker core").groups.is_empty());
    file.project = ProjectNotes::Wanted {
        manifest: ManifestRole::Manifest,
    };
    let r2 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    r2.status.expect("manifest");
    let groups = &scratch.core_mut().expect("returned worker core").groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups.keys().next().expect("opened group").language,
        FileLanguage::Unclaimed
    );
    assert_eq!(sink.1, 1_usize);
    check_worker_recovery(&service, file, &mut scratch, &mut findings, &mut sink);
    let failing = [TestStub(true, 0_usize)];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    file.project = ProjectNotes::Unwanted;
    file.rules = EnabledRules {
        selection: SelectionNumber::from(1_u32),
        rules: &enabled,
    };
    file.project_tables = &failing;
    let r3 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    assert!(matches!(r3.status, Err(ScanError::ProjectTables(_))));
    scratch.close();
}

fn check_worker_recovery<'s>(
    service: &'s ScanService<TestStub>,
    file: ScanFile<'_, TestStub, TestStub>,
    scratch: &mut ScanScratch<'s, TestStore, LocateService<Off>, TestStub, StubWorker<'s>, Off>,
    findings: &mut FileAnswers<TestStore>,
    sink: &mut TestStub,
) {
    // Drive a real scan through the worker loan and an aborting language reader.
    scratch.workers.push(Some(StubWorker(service)));
    let claimed = ScanFile {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        ..file
    };
    let aborted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.scan(claimed, scratch, findings, sink)
    }));
    let _payload = aborted.expect_err("the language reader aborted");
    assert!(
        scratch
            .core_mut()
            .expect("returned worker core")
            .visit_tree
            .is_some()
    );
    let recovered = service.scan(file, scratch, findings, sink);
    recovered.status.expect("manifest after worker unwinds");
    assert_eq!(sink.1, 2_usize);
}
