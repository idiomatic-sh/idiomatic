//! Contract-only cross-file doubles: `TwoShardSpread`, `SelectiveBudget`, and `scan_file_into_handover`.
use crate::fake_store::Store;
use crate::scan_factory::{DemoHost, DemoProjectTables};
use ryo_engine::answers::types::AbsentWord;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::cross_file::interface::ProjectSessionServicePort as _;
use ryo_engine::cross_file::types::Handover;
use ryo_engine::cross_file::types::ProjectInputs;
use ryo_engine::cross_file::types::ShardCount;
use ryo_engine::cross_file::types::ShardOrdinal;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_engine::scan::interface::ScanPreparationServicePort as _;
use ryo_engine::scan::interface::ScanWorkersServicePort as _;
use ryo_engine::scan::interface::WorkerStateServicePort as _;
use ryo_engine::scan::types::BindingPlace;
use ryo_engine::scan::types::EnabledRule;
use ryo_engine::scan::types::EnabledRules;
use ryo_engine::scan::types::ExecutablePermission;
use ryo_engine::scan::types::FileAnswers;
use ryo_engine::scan::types::FileBytes;
use ryo_engine::scan::types::FileLanguage;
use ryo_engine::scan::types::FileRead;
use ryo_engine::scan::types::JobRules;
use ryo_engine::scan::types::ProjectNotes;
use ryo_engine::scan::types::RequestPlace;
use ryo_engine::scan::types::ScanFile;
use ryo_engine::scan::types::ScanInputs;
use ryo_engine::scan::types::ScanLanguage;
use ryo_engine::scan::types::ScanLoad;
use ryo_engine::scan::types::ScanTarget;
use ryo_engine::scan::types::SelectionNumber;
use ryo_engine::scan::types::SyntaxGate;
use ryo_engine::screen::types::ScreenRequirements;
use ryo_engine::shard_spread::interface::DispatchServicePort;
use ryo_engine::shard_spread::interface::ShardSpreadServicePort as CrossFileSpread;
use ryo_engine::shard_spread::types::CrossFileJobs;
use ryo_engine::shard_spread::types::JobAnswers;
use ryo_programs::load::types::{ProgramAbsentWordView, ProgramSymbolsView};

use crate::walk_fixture::DemoFileProject;
use crate::{program_factory, scan_factory, screen_fixture, walk_fixture};
use instrumentation::Instruments;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::types::LanguageNaming;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::atomic::{AtomicUsize, Ordering};

type CrossFileStore = Store;
type CrossFileAnswerTable = <Store as Tables>::Answers;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

/// Two-shard `CrossFileSpread` running shard 1 before shard 0 to prove order restoration.
#[derive(Clone, Copy)]
pub(crate) struct TwoShardSpread {
    pub(crate) expected: CrossFileJobs,
}

pub(crate) struct Pair<'a, R>(&'a TwoShardSpread, R);
impl<'a, R> From<(&'a TwoShardSpread, R)> for Pair<'a, R> {
    fn from((spread, runner): (&'a TwoShardSpread, R)) -> Self {
        Self(spread, runner)
    }
}
impl CrossFileSpread<CrossFileStore> for TwoShardSpread {
    type Session<'a, R>
        = Pair<'a, R>
    where
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<CrossFileAnswerTable>, CrossFileError>
            + Sync
            + 'a;
    fn width(&self) -> ShardCount {
        ShardCount::from(2_u32)
    }
}
impl<R> DispatchServicePort<CrossFileStore> for Pair<'_, R>
where
    R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<CrossFileAnswerTable>, CrossFileError>
        + Sync,
{
    fn spread(
        self,
        jobs: CrossFileJobs,
    ) -> Result<JobAnswers<CrossFileAnswerTable>, CrossFileError> {
        assert_eq!(jobs.group_count, self.0.expected.group_count);
        assert_eq!(jobs.registered_work, self.0.expected.registered_work);
        let width = self.0.width();
        let mut all = (self.1)(ShardOrdinal::from(1_u32), width)?;
        all += (self.1)(ShardOrdinal::from(0_u32), width)?;
        Ok(all)
    }
}

/// `RuleBudgetServicePort` double refusing check ordinal `exceed_call` with `BudgetCheck::Exceeds` or returning a read error.
pub(crate) struct SelectiveBudget {
    pub exceed_call: Option<usize>,
    pub calls: AtomicUsize,
    pub read_error: Option<ToolMessage>,
}

impl RuleBudgetServicePort for SelectiveBudget {
    fn check(&self) -> Result<BudgetCheck, ToolMessage> {
        if let Some(msg) = &self.read_error {
            return Err(msg.clone());
        }
        let idx = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        if self.exceed_call == Some(idx) {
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
    I: Instruments + 'static,
{
    let scan_svc = scan_factory::scan_service(kit.clone());
    let reqs = ScreenRequirements::for_programs(programs);
    let conn = walk_fixture::demo_connection("alpha", kit.clone());
    let linked = program_factory::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let vocabulary = crate::graph::vocabulary(&conn, kit);
    let languages = [ScanLanguage {
        vocabulary: &vocabulary,
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs,
        requirements: &reqs,
    }];
    let bindings = [scan_factory::make_scan_binding(0_u32)];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        bindings: &places,
    }];
    let hosts: [DemoHost; 0] = [];
    let shared = scan_factory::prepare(&scan_svc, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths,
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
    let absent = ProgramAbsentWordView::from(programs).0;
    let mut handover = svc.handover(
        ProgramSymbolsView::from(programs).0,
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
        crate::project_fixture::scan(
            &scan_svc,
            &mut scratch,
            &mut sink,
            &observe,
            &projects,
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
                project: ProjectNotes::Unwanted,
                executable: Ok(ExecutablePermission::NotExecutable),
                root: &root,
            },
            &mut answers,
        )
        .status
        .expect("scan into FileHandover succeeds");
    }
    scratch.close();
    handover
}

/// Exercise the public project-session contract against the selected observer.
pub(crate) fn population<C>(
    service: &C,
    observe: &DemoFileProject,
    programs: &Programs,
    rules: &[RuleOrdinal],
    inputs: ProjectInputs<'_>,
) -> C::Population
where
    C: CrossFileServicePort,
{
    C::Project::from((service, observe)).project_population(programs, rules, inputs)
}
