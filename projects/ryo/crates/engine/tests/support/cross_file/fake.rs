//! Contract-only cross-file doubles: `TwoShardSpread`, `SelectiveBudget`, and `scan_file_into_handover`.
use crate::fake_store::Store;
use crate::scan_builder::{DemoHost, DemoProjectTables};
use crate::subject::{
    AbsentWord, BindingPlace, BudgetCheck, CrossFileError, CrossFileJobs, CrossFileServicePort,
    CrossFileSpread, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, Handover, JobAnswers, JobRules, ProjectNotes, RequestPlace, RowKeeping,
    ScanFile, ScanInputs, ScanLanguage, ScanLoad, ScanServicePort as _, ScanTarget,
    ScanWorkers as _, ScreenRequirements, SelectionNumber, ShardCount, ShardOrdinal, SyntaxGate,
    WorkerState as _,
};
use crate::walk_fixture::DemoFileProject;
use crate::{program_builder, scan_builder, screen_fixture, walk_fixture};
use instrumentation::Instruments;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_language::{
    LanguageNaming, LanguageNumber, ProjectSearchScope, RootPath, SourcePath, ToolMessage,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use ryo_table::tables::types::WorkerShare;

type CrossFileStore = Store;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

/// Two-shard `CrossFileSpread` running shard 1 before shard 0 to prove order restoration.
#[derive(Clone, Copy, Default)]
pub(crate) struct TwoShardSpread;

impl CrossFileSpread<CrossFileStore> for TwoShardSpread {
    fn spread(
        &self,
        jobs: CrossFileJobs<
            impl Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<CrossFileStore>, CrossFileError>
            + Sync,
        >,
    ) -> Result<JobAnswers<CrossFileStore>, CrossFileError> {
        let mut all = JobAnswers::new();
        all.append(jobs.run_shard(ShardOrdinal::from(1_u32), ShardCount::from(2_u32))?);
        all.append(jobs.run_shard(ShardOrdinal::from(0_u32), ShardCount::from(2_u32))?);
        Ok(all)
    }
}

/// `RuleBudgetServicePort` double refusing `exceed_rule` with `BudgetCheck::Exceeds` or returning a read error.
#[derive(Clone)]
pub(crate) struct SelectiveBudget {
    pub exceed_rule: Option<RuleOrdinal>,
    pub read_error: Option<ToolMessage>,
}

impl RuleBudgetServicePort for SelectiveBudget {
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        if let Some(msg) = &self.read_error {
            return Err(msg.clone());
        }
        if self.exceed_rule == Some(rule) {
            Ok(BudgetCheck::Exceeds)
        } else {
            Ok(BudgetCheck::Fits)
        }
    }
}

/// Scans one file with a real `ScanService` into a fresh `Handover` via `FileHandover`.
pub(crate) fn scan_file_into_handover<I>(
    kit: I,
    svc: &impl CrossFileServicePort<Store = CrossFileStore, Instruments = I>,
    programs: &Programs,
    paths: &[SourcePath<'_>],
    file_id: u32,
    bytes: &[u8],
) -> Handover<CrossFileStore>
where
    I: Instruments,
{
    let scan_svc = scan_builder::scan_service(kit.clone());
    let reqs = ScreenRequirements::for_programs(programs);
    let conn = walk_fixture::demo_connection("alpha", kit);
    let linked = program_builder::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        connection: &conn,
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs,
        requirements: &reqs,
    }];
    let bindings = [scan_builder::make_scan_binding(0_u32)];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        bindings: &places,
    }];
    let hosts: [DemoHost; 0] = [];
    let shared = scan_svc.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths,
        hosted: &hosts,
    });
    let mut scratch = scan_svc.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let observe = DemoFileProject(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [DemoProjectTables; 0] = [];
    let mut answers = FileAnswers::default();
    let absent = ryo_programs::absent_word(programs);
    let mut handover = svc.handover(
        ryo_programs::symbols(programs),
        AbsentWord::Known(absent),
        &[],
    );
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AcceptedOnly,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0_u32),
    }];
    {
        let mut sink = svc.file(&mut handover);
        scan_svc
            .scan(
                ScanFile {
                    file: FileId::from(file_id),
                    path: paths[usize::try_from(file_id).unwrap_or(0)],
                    language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
                    read: FileRead::Available {
                        bytes: FileBytes::from(bytes),
                        executable: ExecutablePermission::NotExecutable,
                    },
                    rules: EnabledRules {
                        selection: SelectionNumber::from(0_u32),
                        rules: &enabled,
                    },
                    naming: LanguageNaming::Detected,
                    observe: &observe,
                    project_tables: &projects,
                    project: ProjectNotes::Unwanted,
                    executable: Ok(ExecutablePermission::NotExecutable),
                    root: &root,
                },
                &mut scratch,
                &mut answers,
                &mut sink,
            )
            .status
            .expect("scan into FileHandover succeeds");
    }
    scratch.close();
    handover
}
