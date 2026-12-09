//! Unit tests for `evaluate_file_body`.

use super::service::evaluate_file_body;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    ProjectFileRead, SinkEvent, WitnessAvailability,
};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::FileAnswers;
use crate::scan::concepts::rule_eval::service::{EvalServices, LentFile};
use crate::scan::concepts::screening_pass::service::{ScreeningPassEnv, ScreeningPassService};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, JobRules, ManifestRole,
    ProjectNotes, ScanFile, ScanInputs, Selection,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use ryo_language::{
    Bytes, FactSource, FilePath, FileProject, LanguageNaming, NoteRequest, ObservedEntries,
    ObservedEntryState, ProjectSearchScope, RootPath, SourcePath,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run,
};
use ryo_plan::BindingNumber;
use ryo_programs::{Bind, BindRequest, BoundPrograms, Programs};
use ryo_relations::{CatalogService, FileId, Relation, TermsService};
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
        _sink: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct EmptyProject;
impl ProjectTables for EmptyProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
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

struct PassEnv;
impl ScreeningPassEnv for PassEnv {
    type Screen = EmptyScreen;
    type Instruments = Off;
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

#[test]
fn evaluate_file_body_emits_manifest_on_unclaimed_file() {
    let hosts: [EmptyHost; 0] = [];
    let paths = [SourcePath::from("project.manifest")];
    let shared = prepare_frozen_scan(
        ScanInputs {
            loads: &[],
            bindings: &[],
            languages: &[],
            targets: &[],
            paths: &paths,
            hosted: &hosts,
        },
        &EmptyBind,
        &EmptyScreen,
        &CatalogService,
        &Off,
    );
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let core = open_worker_core(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&[]),
        &factory,
        &LocateService::new(Off),
        &TermsService,
        &Off,
    );
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new());

    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [EmptyProject; 0] = [];
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("project.manifest"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"k=v"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &projects,
        project: ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest,
        },
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let demand = FileDemand {
        relations: Vec::new(),
        named: Vec::new(),
        needs_fields: Presence::Absent,
        needs_words: Presence::Absent,
        needs_native: Presence::Absent,
        has_cut: Presence::Absent,
        initial_refusals: Vec::new(),
        has_plan: Presence::Absent,
    };
    let pass = ScreeningPassService::<PassEnv>::new(EmptyScreen, Off);
    let services = EvalServices {
        pass: &pass,
        runner: &EmptyRunner,
        catalog: &CatalogService,
        instruments: &Off,
    };
    let mut findings = FileAnswers::default();
    let mut manifests = Vec::new();
    let mut sink = |event: SinkEvent<'_, '_, TestStore>| {
        if let SinkEvent::Manifest { file: fid, text } = event {
            manifests.push((fid, text));
        }
        Ok(())
    };
    let res = evaluate_file_body::<_, _, _, _, dyn FactSource, _, _, _, _>(
        services,
        &file,
        &demand,
        Option::<LentFile<'_, dyn FactSource>>::None,
        &mut scratch,
        &mut findings,
        &mut sink,
    );
    res.status.expect("evaluate ok");
    assert_eq!(manifests.len(), 1_usize);
}
