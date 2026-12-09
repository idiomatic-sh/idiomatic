//! Unit tests for `ScreeningPassService`.

use super::interface::ScreeningPass as _;
use super::service::{ScreeningPassEnv, ScreeningPassService};
use super::types::FileLend;
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{ProjectFileRead, WitnessAvailability};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use crate::scan::concepts::file_visit::types::ScanScratch;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::errors::FileRefusal;
use crate::scan::interface::WorkerState as _;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, InputReadFailure, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, Selection, SyntaxGate,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use ryo_language::{
    Bytes, FactSource, FilePath, FileProject, LanguageNaming, NoteRequest, ObservedEntries,
    ObservedEntryState, ProjectSearchScope, RootPath, SourcePath,
};
use ryo_operators::{HostedNumber, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{
    Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, Programs, RuleReads,
};
use ryo_relations::{CatalogService, FileId, Relation, TermsService};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{ColumnNumber, Count, Shape, TableFill, WorkerShare};
use ryo_tree::LocateService;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestHost;
impl HostTables for TestHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct TestProject;
impl ProjectTables for TestProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        _output: &mut W,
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
        _fills: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        Ok(ProjectFileRead::default())
    }
}

struct DummyObserve(ProjectSearchScope);
impl FileProject for DummyObserve {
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
            .map(|entry| BindEntry {
                rule: entry.rule,
                binding: entry.binding,
                result: Ok(BoundRule {
                    emit: BoundEmit {
                        node: 0_u32.into(),
                        subject: ColumnNumber::from(0_u32),
                        key: Box::new([]),
                    },
                    cut: RuleCut::FileLocal,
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

struct RecordingScreen {
    contents_calls: AtomicUsize,
    checks_calls: AtomicUsize,
}

impl Screen for RecordingScreen {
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
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let _prev = self.contents_calls.fetch_add(1_usize, Ordering::Relaxed);
        for verdict in verdicts {
            *verdict = Verdict::Skip;
        }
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
        let _prev = self.checks_calls.fetch_add(1_usize, Ordering::Relaxed);
    }
}

struct TestPassEnv;
impl ScreeningPassEnv for TestPassEnv {
    type Screen = RecordingScreen;
    type Instruments = Off;
}

#[test]
fn screening_pass_runs_contents_and_checks_and_bypasses_contents_on_failed_read() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let programs = ryo_programs::load::service::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::new(),
    );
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
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let hosts: [TestHost; 0] = [];
    let inputs = ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    };
    let screen = RecordingScreen {
        contents_calls: AtomicUsize::new(0_usize),
        checks_calls: AtomicUsize::new(0_usize),
    };
    let frozen = prepare_frozen_scan(inputs, &StubBind, &screen, &CatalogService, &Off);
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let locate = LocateService::new(Off);
    let core = open_worker_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
        &stores,
        &locate,
        &TermsService,
        &Off,
    );
    let open_counters = core.open_counters;
    let mut scratch: ScanScratch<'_, _, _, TestHost> =
        ScanScratch::from_parts(Some(core), open_counters, Vec::new());
    let pass = ScreeningPassService::<TestPassEnv>::new(screen, Off);

    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [TestProject; 0] = [];

    let ok_file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"hello"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &enabled,
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let screened = pass.pass::<dyn FactSource>(&ok_file, FileLend::NotLent, &mut scratch);
    assert_eq!(screened.rules().len(), 1_usize);
    assert_eq!(screened.rules()[0].verdict, Verdict::Skip);

    let failed = InputReadFailure::from("unreadable".to_owned());
    let fail_file = ScanFile {
        read: FileRead::Unreadable(&failed),
        ..ok_file
    };
    let screened_fail = pass.pass::<dyn FactSource>(&fail_file, FileLend::NotLent, &mut scratch);
    // Failed read bypasses contents exclusion, so verdict stays Run.
    assert_eq!(screened_fail.rules()[0].verdict, Verdict::Run);
    scratch.close();
}
