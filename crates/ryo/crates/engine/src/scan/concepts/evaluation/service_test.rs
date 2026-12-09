//! Unit tests for `evaluate_file_body`.

use super::service::evaluate_file_body;
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    ProjectFileRead, SinkEvent, WitnessAvailability,
};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use crate::scan::concepts::file_visit::types::{FileDemand, GroupKey, ScanScratch};
use crate::scan::concepts::outcomes::types::{BindingPlace, FileAnswers};
use crate::scan::concepts::rule_eval::service::EvalServices;
use crate::scan::concepts::screening_pass::service::{ScreeningPassEnv, ScreeningPassService};
use crate::scan::errors::{FileRefusal, ProjectRefusal, ScanError};
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ManifestRole, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, Selection, SyntaxGate,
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
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{
    Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, Programs, RuleReads,
};
use ryo_relations::{CatalogService, FileId, Relation, TermsService};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{CellWord, ColumnNumber, Count, Shape, TableFill, WorkerShare};
use ryo_tree::LocateService;
use std::collections::BTreeMap;
use std::path::Path;

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct EmptyHost;
impl HostTables for EmptyHost {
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

struct EmptyProject {
    fail: bool,
}
impl ProjectTables for EmptyProject {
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
        if self.fail {
            Err(FileRefusal::Project(ProjectRefusal::from(
                "boom".to_owned(),
            )))
        } else {
            Ok(ProjectFileRead::default())
        }
    }
}

struct StubObserve(ProjectSearchScope);
impl FileProject for StubObserve {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

fn empty_bound_rule() -> BoundRule {
    BoundRule {
        emit: BoundEmit {
            node: PlanNodeId::from(0_u32),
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
    }
}

struct EmptyBind;
impl Bind for EmptyBind {
    fn bind(&self, _: &Programs, request: BindRequest<'_>, _: &mut impl Intern) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|worker| BindEntry {
                rule: worker.rule,
                binding: worker.binding,
                result: Ok(empty_bound_rule()),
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

struct EmptyScreen;
impl Screen for EmptyScreen {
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

struct PassEnv;
impl ScreeningPassEnv for PassEnv {
    type Screen = EmptyScreen;
    type Instruments = Off;
}

struct EmptyRunner;
impl Run<TestStore> for EmptyRunner {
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
        _: &[CellWord],
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

fn translate_word(
    scratch: &mut ScanScratch<'_, TestStore, LocateService<Off>, EmptyHost>,
    key: GroupKey,
    text: &[u8],
) -> (ryo_symbols::TextId, CellWord) {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let id = dict.intern(TextBytes::from(text));
    let wg = scratch
        .core_mut()
        .expect("core")
        .groups
        .get_mut(&key)
        .expect("group");
    let map = wg
        .file_word_cache
        .snapshot(&dict, &mut wg.dictionary, &wg.reserved);
    (
        id,
        ryo_table::table::service::run_word(&map, CellWord::from(u64::from(u32::from(id)))),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test drives manifest emission and ProjectTables error cleanup across two file visits."
)]
#[test]
fn evaluate_file_body_emits_manifest_and_resets_on_project_tables_error() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let programs = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::new(),
    );
    let req = ScreenRequirements::default();
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &req,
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
    let paths = [SourcePath::from("project.manifest")];
    let hosts: [EmptyHost; 0] = [];
    let shared = prepare_frozen_scan(
        ScanInputs {
            loads: &loads,
            bindings: &bindings,
            languages: &[],
            targets: &targets,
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
        JobRules(&places),
        &factory,
        &LocateService::new(Off),
        &TermsService,
        &Off,
    );
    let key = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new());
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let pass = ScreeningPassService::<PassEnv>::new(EmptyScreen, Off);
    let services = EvalServices {
        pass: &pass,
        runner: &EmptyRunner,
        catalog: &CatalogService,
        instruments: &Off,
    };
    let mut file = ScanFile {
        file: FileId::from(0_u32),
        path: paths[0],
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
        project_tables: &[],
        project: ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest,
        },
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let (mut findings, mut manifests) = (FileAnswers::default(), Vec::new());
    {
        let mut sink = |event: SinkEvent<'_, '_, TestStore>| {
            if let SinkEvent::Manifest { file: fid, text } = event {
                manifests.push((fid, text));
            }
            Ok(())
        };
        evaluate_file_body::<_, _, _, _, dyn FactSource, _, _, _, _>(
            services,
            &file,
            &FileDemand::default(),
            None,
            &mut scratch,
            &mut findings,
            &mut sink,
        )
        .status
        .expect("evaluate ok");
    }
    assert_eq!(manifests.len(), 1_usize);

    let (id_file1, stale_word) = translate_word(&mut scratch, key, b"stale_from_file1");
    let fail_projects = [EmptyProject { fail: true }];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    file.rules.rules = &enabled;
    file.project_tables = &fail_projects;
    file.project = ProjectNotes::Unwanted;
    let mut noop_sink = |_: SinkEvent<'_, '_, TestStore>| Ok(());
    let err_res = evaluate_file_body::<_, _, _, _, dyn FactSource, _, _, _, _>(
        services,
        &file,
        &FileDemand::default(),
        None,
        &mut scratch,
        &mut findings,
        &mut noop_sink,
    );
    assert!(matches!(err_res.status, Err(ScanError::ProjectTables(_))));

    let (id_file2, fresh_word) = translate_word(&mut scratch, key, b"fresh_in_file2");
    assert_eq!(id_file1, id_file2);
    assert_ne!(fresh_word, stale_word);
}
