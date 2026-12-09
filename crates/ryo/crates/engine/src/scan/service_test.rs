//! End-to-end unit tests for `ScanService`, `ScanWorkers`, `WorkerState`, and `WorkerFile::visit_with`.

use crate::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, EnabledRule,
    EnabledRules, ExecutablePermission, FileAnswers, FileBytes, FileLanguage, FileLend, FileRead,
    FileRefusal, HostTables, JobRules, ManifestRole, ProjectFileRead, ProjectNotes, ProjectTables,
    RequestPlace, RowKeeping, Scan as _, ScanBinding, ScanEnv, ScanError, ScanFile, ScanInputs,
    ScanLoad, ScanResult, ScanScratch, ScanService, ScanTarget, ScanWorkers as _, Screen,
    ScreenFile, ScreenRequirements, ScreenScratch, ScreenTarget, ScreenedFile, ScreeningPass,
    Screens, Selection, SelectionNumber, SyntaxGate, Verdict, WholeFileOpeners, WholeFileWorker,
    WitnessAvailability, WorkerFile, WorkerState as _,
};
use instrumentation::Off;
use ryo_language::{
    Bytes, FactSource, FilePath, FileProject, FileRelation, LanguageNaming, LanguageNumber,
    ManifestText, NoteRequest, NumberedConsumer, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RelationNeeds, RootPath, SourcePath, Symbols, TypedReader, WalkError,
    WalkRequest,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run,
};
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{
    Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, Programs, RuleReads,
};
use ryo_relations::{CatalogService, FileId, Relation, TermsService};
use ryo_store::{ColumnPoolService, Store, Stores, WorkerTable};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{ColumnNumber, Count, Shape, TableError, TableFill, WorkerShare};
use ryo_tree::{FileTree, LocateService};
use std::collections::BTreeMap;
use std::path::Path;

type TestStore = Store<ColumnPoolService<Off>, Off>;
type TestTable = WorkerTable<ColumnPoolService<Off>, Off>;

const UNDECLARED: ProjectSearchScope = ProjectSearchScope::Undeclared;

#[derive(Clone, Copy, Default)]
struct TestStub(bool, usize);

impl HostTables for TestStub {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(&self, _: HostedNumber, _: &mut Dictionary, _: &mut W) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

impl ProjectTables for TestStub {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
        _: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<W>(
        &self,
        _: FileId,
        _: SourcePath<'_>,
        _: &dyn FileProject,
        _: &Bytes,
        _: FileLanguage,
        _: &[Relation],
        _: &mut Dictionary,
        _: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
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
impl ScreeningPass<TestStore, LocateService<Off>, Self, Self> for TestStub {
    fn pass<F>(
        &self,
        _: &ScanFile<'_, Self>,
        _: FileLend<'_, '_, F>,
        _: &mut ScanScratch<'_, TestStore, LocateService<Off>, Self>,
    ) -> ScreenedFile
    where
        F: FactSource + ?Sized,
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
        ryo_programs::bind::service::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}
impl Run<TestStore> for TestStub {
    fn run(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn as_of_excluding(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &[ryo_table::CellWord],
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}
impl TypedReader for TestStub {
    fn visit(
        &mut self,
        _: WalkRequest<'_>,
        _: RelationNeeds<'_>,
        _: &[&FileRelation],
        _: &dyn FileProject,
        _: &mut FileTree,
        _: &mut Symbols,
        _: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        Ok(())
    }
}
struct StubWorker<'s>(&'s ScanService<TestStub>);
impl WholeFileWorker<TestStore, LocateService<Off>, TestStub, TestStub> for StubWorker<'_> {
    fn scan(
        &mut self,
        file: WorkerFile<'_, '_, TestStore, LocateService<Off>, TestStub, TestStub>,
    ) -> ScanResult {
        let mut reader = TestStub(false, 0_usize);
        file.visit_with(self.0, &mut reader)
    }
}
impl WholeFileOpeners<TestStore, LocateService<Off>, TestStub, TestStub, ScanService<TestStub>>
    for TestStub
{
    type Worker<'s> = StubWorker<'s>;
    fn open<'s>(&'s self, _: LanguageNumber, scan: &'s ScanService<Self>) -> Self::Worker<'s> {
        StubWorker(scan)
    }
}
impl CrossFileSink<TestStore> for TestStub {
    fn carry<'t>(
        &mut self,
        _: CarrySource<'_>,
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
    type Host = Self;
    type Project = Self;
    type Openers = Self;
    type Stores = Stores<ColumnPoolService<Off>, Off>;
    type ScreeningPass = Self;
    type Run = Self;
    type Bind = Self;
    type PrepareScreens = Self;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Locate = LocateService<Off>;
    type Instruments = Off;
}

fn make_service_and_programs() -> (ScanService<TestStub>, Programs) {
    let stub = TestStub::default();
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let locate = LocateService::new(Off);
    let service = ScanService::new(
        stub,
        stub,
        stores,
        stub,
        stub,
        locate,
        CatalogService,
        TermsService,
        stub,
        Off,
    );
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let frozen = ryo_symbols::intern::service::freeze(dict);
    (
        service,
        ryo_programs::load::service::programs(frozen, absent, Vec::new(), Vec::new()),
    )
}

#[test]
fn scan_handles_no_work_manifest_and_layout_fault() {
    let (service, programs) = make_service_and_programs();
    let reqs = ScreenRequirements::default();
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
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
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
        Count::from(1_usize)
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
            selection: Selection::Common(SelectionNumber::from(0_u32)),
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
    file.project = ProjectNotes::Wanted {
        manifest: ManifestRole::Manifest,
    };
    let r2 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    r2.status.expect("manifest");
    assert_eq!(sink.1, 1_usize);
    let failing = [TestStub(true, 0_usize)];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    file.project = ProjectNotes::Unwanted;
    file.rules = EnabledRules {
        selection: Selection::Individual,
        rules: &enabled,
    };
    file.project_tables = &failing;
    let r3 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    assert!(matches!(r3.status, Err(ScanError::ProjectTables(_))));
    scratch.close();
}
