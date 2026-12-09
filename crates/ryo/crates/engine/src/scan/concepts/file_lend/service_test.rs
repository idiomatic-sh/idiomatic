//! Unit tests for `visit_with_reader` and `effective_notes`.

use super::service::{effective_notes, visit_with_reader};
use super::types::{WorkerFile, WorkerFileParts};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    ProjectFileRead, SinkEvent, WitnessAvailability,
};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{BindingPlace, FileAnswers};
use crate::scan::concepts::rule_eval::service::EvalServices;
use crate::scan::concepts::screening_pass::service::{ScreeningPassEnv, ScreeningPassService};
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile, ScanInputs, ScanLoad,
    ScanTarget, Selection, SyntaxGate,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use ryo_language::{
    Bytes, FilePath, FileProject, FileRelation, LanguageNaming, NoteRequest, NumberedConsumer,
    ObservedEntries, ObservedEntryState, ProjectSearchScope, RelationNeeds, RootPath, SourcePath,
    Symbols, TypedReader, WalkError, WalkRequest,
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
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{ColumnNumber, Count, Shape, TableFill, WorkerShare};
use ryo_tree::{FileTree, LocateService};
use std::collections::BTreeMap;
use std::path::Path;

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct EmptyHost;
impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _sink: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct StubProject {
    wants_notes: NoteRequest,
}
impl ProjectTables for StubProject {
    fn reads_in_visit(&self) -> NoteRequest {
        self.wants_notes
    }
    fn witness<W>(
        &self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        _sink: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<W>(
        &self,
        _file: FileId,
        _path: SourcePath<'_>,
        _observe: &dyn FileProject,
        _notes: &Bytes,
        _language: FileLanguage,
        _wanted: &[Relation],
        _words: &mut Dictionary,
        _sinks: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        Ok(ProjectFileRead::default())
    }
}

struct StubObserve(ProjectSearchScope);
impl FileProject for StubObserve {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

struct StubBind;
impl Bind for StubBind {
    fn bind(
        &self,
        _programs: &Programs,
        request: BindRequest<'_>,
        _words: &mut impl Intern,
    ) -> BoundPrograms {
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

struct StubScreen;
impl Screen for StubScreen {
    fn prepare_screens(
        &self,
        _programs: &Programs,
        _requirements: &ScreenRequirements,
        _bound: &BoundPrograms,
        _admitted: &[RuleOrdinal],
        _target: ScreenTarget<'_>,
        _words: &mut impl Intern,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
    fn checks<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
}

struct StubPassEnv;
impl ScreeningPassEnv for StubPassEnv {
    type Screen = StubScreen;
    type Instruments = Off;
}

struct StubRunner;
impl Run<TestStore> for StubRunner {
    fn run(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn as_of_excluding(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _excluded_files: &[ryo_table::CellWord],
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

struct FailingReader {
    walk_err: Option<WalkError>,
}
impl TypedReader for FailingReader {
    fn visit(
        &mut self,
        _request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        _named: &[&FileRelation],
        _project: &dyn FileProject,
        _tree: &mut FileTree,
        _symbols: &mut Symbols,
        _consumer: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        if let Some(err) = self.walk_err {
            return Err(err);
        }
        Ok(())
    }
}

fn empty_programs() -> Programs {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::new(),
    )
}

fn make_scan_file<'a>(
    enabled: &'a [EnabledRule],
    observe: &'a StubObserve,
    projects: &'a [StubProject],
    root: &'a RootPath,
) -> ScanFile<'a, StubProject> {
    ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"x"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: enabled,
        },
        naming: LanguageNaming::Detected,
        observe,
        project_tables: projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

#[test]
fn visit_with_reader_reports_not_delivered_walk_error_and_effective_notes() {
    let programs = empty_programs();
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
    let hosts: [EmptyHost; 0] = [];
    let paths = [SourcePath::from("a.src")];
    let shared = prepare_frozen_scan(
        ScanInputs {
            loads: &loads,
            bindings: &bindings,
            languages: &[],
            targets: &targets,
            paths: &paths,
            hosted: &hosts,
        },
        &StubBind,
        &StubScreen,
        &CatalogService,
        &Off,
    );
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let core = open_worker_core(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
        &stores,
        &LocateService::new(Off),
        &TermsService,
        &Off,
    );
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new());

    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects = [StubProject {
        wants_notes: NoteRequest::Wanted,
    }];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let file = make_scan_file(&enabled, &observe, &projects, &root);
    assert_eq!(effective_notes(&file, &bindings), NoteRequest::Wanted);

    let pass = ScreeningPassService::<StubPassEnv>::new(StubScreen, Off);
    let services = EvalServices {
        pass: &pass,
        runner: &StubRunner,
        catalog: &CatalogService,
        instruments: &Off,
    };
    let mut findings = FileAnswers::default();
    let mut sink = |_: SinkEvent<'_, '_, TestStore>| Ok(());

    let wf_none = WorkerFile::from_parts(WorkerFileParts {
        file,
        demand: FileDemand::default(),
        scratch: &mut scratch,
        findings: &mut findings,
        sink: &mut sink,
    });
    let mut silent = FailingReader { walk_err: None };
    let silent_res = visit_with_reader(wf_none, services, &mut silent);
    assert!(matches!(silent_res.status, Err(ScanError::NotDelivered)));

    let wf_err = WorkerFile::from_parts(WorkerFileParts {
        file,
        demand: FileDemand::default(),
        scratch: &mut scratch,
        findings: &mut findings,
        sink: &mut sink,
    });
    let mut broken = FailingReader {
        walk_err: Some(WalkError::Unsupported),
    };
    let broken_res = visit_with_reader(wf_err, services, &mut broken);
    assert!(matches!(
        broken_res.status,
        Err(ScanError::Walk(WalkError::Unsupported))
    ));
}
