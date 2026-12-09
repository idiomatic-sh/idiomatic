//! Contract-only `ScanService` session runner eliminating repetitive share/open boilerplate.

use crate::program_builder::linked_language;
use crate::recorder::PointLog;
use crate::scan_builder::{
    DemoHost, DemoProjectTables, DemoScanEnv, RecordingSink, make_scan_binding, make_scan_file,
    scan_service,
};
use crate::screen_fixture::{available_offer, demo_fields, demo_kinds, screen_language};
use crate::subject::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, InputReadFailure, JobRules, ProjectNotes, RequestPlace, RowKeeping,
    Scan as _, ScanInputs, ScanLanguage, ScanLoad, ScanResult, ScanService, ScanTarget,
    ScanWorkers, ScreenRequirements, Selection, SyntaxGate, WorkerState as _,
};
use crate::walk_fixture::{DemoFileProject, demo_connection};
use instrumentation::Off;
use ryo_language::{LanguageNumber, ProjectSearchScope, RootPath, SourcePath};
use ryo_programs::Programs;
use ryo_relations::{FileId, Relation};
use ryo_store::{ColumnPoolService, Store};
use ryo_table::{Count, WorkerShare};

type HarnessStore = Store<ColumnPoolService<Off>, Off>;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

/// Configuration describing a single-language `ScanService` test harness.
pub(crate) struct ScanHarnessSpec<'a> {
    pub programs: &'a Programs,
    pub supplied_relations: &'a [Relation],
    pub offered_relations: &'a [Relation],
    pub rule_count: usize,
    pub unclaimed_count: usize,
    pub paths: &'a [SourcePath<'a>],
}

/// Active worker handle yielded by `with_scan_worker`.
pub(crate) struct ScanSession<'s, 'a> {
    pub service: &'s ScanService<DemoScanEnv<PointLog>>,
    pub scratch: <ScanService<DemoScanEnv<PointLog>> as ScanWorkers>::Scratch<'s>,
    pub places: &'a [BindingPlace],
    pub sink: &'a mut RecordingSink,
    pub paths: &'a [SourcePath<'a>],
    pub observe: DemoFileProject,
    pub root: RootPath,
}

impl ScanSession<'_, '_> {
    /// Scans an available claimed file and returns `(outcome, answers)`.
    pub(crate) fn scan_claimed(
        &mut self,
        file_idx: u32,
        bytes: &[u8],
        executable: ExecutablePermission,
        selection: Selection,
        rules: &[EnabledRule],
        notes: ProjectNotes,
    ) -> (ScanResult, FileAnswers<HarnessStore>) {
        self.scan_with_read(
            file_idx,
            FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            FileRead::Available {
                bytes: FileBytes::from(bytes),
                executable,
            },
            selection,
            rules,
            notes,
            Ok(executable),
        )
    }

    /// Scans a file with an explicit `FileLanguage`, `FileRead`, and executable result.
    #[expect(
        clippy::too_many_arguments,
        reason = "test helper mirrors ScanFile fields"
    )]
    pub(crate) fn scan_with_read(
        &mut self,
        file_idx: u32,
        language: FileLanguage,
        read: FileRead<'_>,
        selection: Selection,
        rules: &[EnabledRule],
        notes: ProjectNotes,
        executable: Result<ExecutablePermission, &InputReadFailure>,
    ) -> (ScanResult, FileAnswers<HarnessStore>) {
        let projects: [DemoProjectTables; 0] = [];
        let mut answers = FileAnswers::default();
        let outcome = self.service.scan(
            make_scan_file(
                FileId::from(file_idx),
                self.paths[usize::try_from(file_idx).unwrap_or(0_usize)],
                language,
                read,
                EnabledRules { selection, rules },
                &self.observe,
                &projects,
                notes,
                executable,
                &self.root,
            ),
            &mut self.scratch,
            &mut answers,
            self.sink,
        );
        (outcome, answers)
    }
}

/// Builds one `EnabledRule` entry.
pub(crate) fn enabled_rule(
    binding: BindingPlace,
    syntax: SyntaxGate,
    rows: RowKeeping,
    request: u32,
) -> EnabledRule {
    EnabledRule {
        binding,
        syntax,
        rows,
        request: RequestPlace::from(request),
    }
}

/// Runs `body` inside an opened `ScanService` worker for `spec`, closing the worker on exit.
pub(crate) fn with_scan_worker<F>(log: &PointLog, spec: &ScanHarnessSpec<'_>, body: F)
where
    F: FnOnce(&mut ScanSession<'_, '_>),
{
    let service = scan_service(log.clone());
    let (reqs, conn) = (ScreenRequirements::default(), demo_connection("alpha"));
    let linked = linked_language("alpha", &KIND_NAMES, spec.supplied_relations);
    let offers: Vec<_> = spec
        .offered_relations
        .iter()
        .map(|&rel| available_offer(rel))
        .collect();
    let (kinds, fields) = (demo_kinds(), demo_fields());
    let screen_lang = screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        connection: &conn,
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: spec.programs,
        requirements: &reqs,
    }];
    let bindings: Vec<_> = (0..spec.rule_count)
        .map(|idx| make_scan_binding(u32::try_from(idx).unwrap_or(0_u32)))
        .collect();
    let places: Vec<BindingPlace> = (0..spec.rule_count)
        .map(|idx| BindingPlace(Count::from(idx)))
        .collect();
    let claimed = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let mut targets = Vec::new();
    if spec.unclaimed_count > 0_usize {
        targets.push(ScanTarget {
            language: FileLanguage::Unclaimed,
            bindings: &places[0..spec.unclaimed_count],
        });
    }
    targets.push(ScanTarget {
        language: claimed,
        bindings: &places,
    });
    let hosts: [DemoHost; 0] = [];
    let shared = service.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: spec.paths,
        hosted: &hosts,
    });
    let scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let mut sink = RecordingSink::default();
    let mut session = ScanSession {
        service: &service,
        scratch,
        places: &places,
        sink: &mut sink,
        paths: spec.paths,
        observe: DemoFileProject(ProjectSearchScope::Undeclared),
        root: RootPath::from("/repo".to_owned()),
    };
    body(&mut session);
    session.scratch.close();
}
