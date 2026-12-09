//! Unit tests for `evaluate_enabled_rule`.

use super::service::evaluate_enabled_rule;
use super::types::{PopulatedLayouts, RuleLoopContext};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use crate::scan::concepts::outcomes::types::{BindingPlace, FileAnswers, RuleAnswer, ScanCounters};
use crate::scan::concepts::rule_eval::service::EvalServices;
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{
    EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, JobRules,
    ProjectNotes, RequestPlace, ScanFile, ScanInputs, Selection, SyntaxGate,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    FactSource, FilePath, FileProject, LanguageNaming, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath, SourcePath,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run,
};
use ryo_plan::BindingNumber;
use ryo_programs::{Bind, BindRequest, BoundPrograms, Programs};
use ryo_relations::{CatalogService, FileId, LanguageName, TermsService};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, Intern};
use ryo_table::{Count, Shape, TableFill, WorkerShare};
use ryo_tree::{LocateService, Presence};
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
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct EmptyBind;
impl Bind for EmptyBind {
    fn bind(
        &self,
        _programs: &Programs,
        _request: BindRequest<'_>,
        _words: &mut impl Intern,
    ) -> BoundPrograms {
        ryo_programs::bind::service::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            Vec::new(),
        )
    }
}

struct EmptyScreen;
impl Screen for EmptyScreen {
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

struct EmptyRunner;
impl Run<TestStore> for EmptyRunner {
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

fn make_empty_file<'a>(
    observe: &'a DummyObserve,
    projects: &'a [()],
    root: &'a RootPath,
) -> ScanFile<'a, ()> {
    ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &[],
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
fn evaluate_enabled_rule_records_initial_refusal() {
    let hosts: [EmptyHost; 0] = [];
    let shared = prepare_frozen_scan(
        ScanInputs {
            loads: &[],
            bindings: &[],
            languages: &[],
            targets: &[],
            paths: &[],
            hosted: &hosts,
        },
        &EmptyBind,
        &EmptyScreen,
        &CatalogService,
        &Off,
    );
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut core = open_worker_core(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&[]),
        &factory,
        &LocateService::new(Off),
        &TermsService,
        &Off,
    );
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [(); 0] = [];
    let enabled = EnabledRule {
        binding: BindingPlace(Count::from(0_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    };
    let file = make_empty_file(&observe, &projects, &root);
    let mut initial_refusals = FxHashMap::default();
    let _old = initial_refusals.insert(
        Count::from(0_usize),
        FileRefusal::Unbound(BindingRefusal::from("missing".to_owned())),
    );
    let lang = LanguageName::from(String::new());
    let populated = PopulatedLayouts {
        tables: FxHashMap::default(),
        partials: FxHashMap::default(),
        visit_projects: Count::from(0_usize),
    };
    let group_named = FxHashMap::default();
    let empty_map = FxHashMap::default();
    let empty_err_map = FxHashMap::default();
    let loop_ctx = RuleLoopContext::<TestStore, ()> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        walk_engine: None,
        language_name: &lang,
        initial_refusals: &initial_refusals,
        verdicts: &[],
        populated: &populated,
        group_named: &group_named,
        empty_map: &empty_map,
        empty_err_map: &empty_err_map,
    };
    let services = EvalServices {
        pass: &(),
        runner: &EmptyRunner,
        catalog: &CatalogService,
        instruments: &Off,
    };
    let mut lent: Option<crate::scan::concepts::rule_eval::service::LentFile<'_, dyn FactSource>> =
        None;
    let mut batches = BTreeMap::new();
    let mut frontiers = Vec::new();
    let mut findings = FileAnswers::default();
    let mut counters = ScanCounters::default();
    evaluate_enabled_rule(
        services,
        Count::from(0_usize),
        &enabled,
        &loop_ctx,
        &mut lent,
        &mut core,
        &mut batches,
        &mut frontiers,
        &mut findings,
        &mut counters,
    );
    assert_eq!(u64::from(counters.refused), 1_u64);
    assert!(matches!(findings.rules[0].answer, RuleAnswer::Refused(_)));
}
