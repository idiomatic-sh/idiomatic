//! Unit tests for `RuleDispatchService` and `flush_buffer_counts`.

use super::service::{RuleDispatchService, flush_buffer_counts};
use super::types::{PopulatedLayouts, QueuedFrontierKind, RuleDispatchState, RuleLoopContext};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::crossing_origins::types::CarriedBlock;
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::service::FileVisitService;
use crate::scan::concepts::file_visit::types::FrozenScan;
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, RuleAnswer, ScanCounters,
};
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, JobRules,
    ProjectNotes, RequestPlace, ScanFile, ScanInputs, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    FilePath, FileProject, LanguageNaming, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath,
};
use ryo_operators::run::interface::WorkerFactory as _;
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run, StepCount,
};
use ryo_plan::BindingNumber;
use ryo_programs::{Bind, BindRequest, BoundPrograms, Programs};
use ryo_relations::{CatalogService, FileId, LanguageName, TermsService};
use ryo_symbols::{Dictionary, Intern};
use ryo_table::{Count, Shape, TableFill, WorkerShare};
use ryo_tree::{LocateService, Presence};
use std::collections::BTreeMap;
use std::path::Path;

type TestStore = Store;

struct EmptyHost;
impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W, K>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary<K>,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
        K: instrumentation::Instruments,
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
        ryo_programs::bound_programs(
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
    fn run<K>(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore, Instruments = K>,
        _resources: &mut impl Resources<Instruments = K>,
    ) -> Result<(), OperatorFault>
    where
        K: instrumentation::Instruments,
    {
        Ok(())
    }
    fn as_of_excluding<K>(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _excluded_files: &[ryo_table::CellWord],
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore, Instruments = K>,
        _resources: &mut impl Resources<Instruments = K>,
    ) -> Result<(), OperatorFault>
    where
        K: instrumentation::Instruments,
    {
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
    rules: &'a [EnabledRule],
    observe: &'a DummyObserve,
    projects: &'a [()],
    root: &'a RootPath,
) -> ScanFile<'a, (), DummyObserve> {
    ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules,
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
fn flush_buffer_counts_accumulates_without_overwriting_prior_totals() {
    let factory = Store::default();
    let buffers = factory.open(WorkerShare(Count::from(1_usize)));
    let mut counters = ScanCounters {
        step_runs: StepCount::from(5_u64),
        nodes_made: StepCount::from(3_u64),
        ..ScanCounters::default()
    };
    flush_buffer_counts(&buffers, &mut counters);
    assert_eq!(counters.step_runs, StepCount::from(5_u64));
    assert_eq!(counters.nodes_made, StepCount::from(3_u64));
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test exercises initial refusal, missing-binding cut refusal, and missing-binding non-cut refusal in one dispatch loop."
)]
#[test]
fn evaluate_enabled_rule_records_initial_refusal_and_never_drops_slots() {
    let hosts: [EmptyHost; 0] = [];
    let visit = FileVisitService::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: EmptyBind,
            prepare_screens: EmptyScreen,
        },
        LocateService::new(Off),
        CatalogService,
        TermsService,
        ryo_symbols::DictionaryFactory::new(Off),
        ryo_tree::FileTreeFactory::new(Off),
        Off,
    );
    let empty_prepared = visit.share(ScanInputs {
        loads: &[],
        bindings: &[],
        languages: &[],
        targets: &[],
        paths: &[],
        hosted: &hosts,
    });
    assert!(empty_prepared.state().groups.is_empty());
    let init_place = BindingPlace(Count::from(0_usize));
    let cut_place = BindingPlace(Count::from(7_usize));
    let non_cut_place = BindingPlace(Count::from(8_usize));
    let mut cut_bindings = FxHashSet::default();
    let _inserted = cut_bindings.insert(cut_place);
    let frozen = FrozenScan::<EmptyHost, Off> {
        bindings: &[],
        languages: &[],
        paths: &[],
        hosted: &hosts,
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings,
        open_counters: OpenCounters::default(),
    };
    let mut core = visit.open_core(&frozen, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [(); 0] = [];
    let enabled_rules = [
        EnabledRule {
            binding: init_place,
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(0_u32),
        },
        EnabledRule {
            binding: cut_place,
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(3_u32),
        },
        EnabledRule {
            binding: non_cut_place,
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(4_u32),
        },
    ];
    let file = make_empty_file(&enabled_rules, &observe, &projects, &root);
    let mut initial_refusals = FxHashMap::default();
    let _old = initial_refusals.insert(
        Count::from(0_usize),
        FileRefusal::Unbound(BindingRefusal::from("missing".to_owned())),
    );
    let lang = LanguageName::from(String::new());
    let populated = PopulatedLayouts {
        tables: BTreeMap::new(),
        partials: FxHashMap::default(),
        visit_projects: Count::from(0_usize),
    };
    let group_named = BTreeMap::new();
    let loop_ctx = RuleLoopContext::<TestStore, (), DummyObserve> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        language_name: &lang,
        initial_refusals: &initial_refusals,
        verdicts: &[],
        populated: &populated,
        group_named: &group_named,
    };
    let dispatch =
        RuleDispatchService::new(EmptyRunner, crate::scan::service_test::test_catalog(), Off);
    let mut lent: Option<LentFile<'_, NoFactSource, Off>> = None;
    let mut batches = BTreeMap::new();
    let mut next_block = CarriedBlock::from(0_u32);
    let mut frontiers = Vec::new();
    let mut findings = FileAnswers::default();
    let mut counters = ScanCounters::default();
    let locator = &mut core.locator;
    let mut state = RuleDispatchState {
        shared: core.shared,
        groups: &mut core.groups,
        empty_tree: &core.empty_tree,
        reader_store: &core.reader_store,
        group_host_tables: &core.group_host_tables,
        empty_hosts: &core.empty_hosts,
        group_batches: &mut batches,
        next_block: &mut next_block,
        queued_frontiers: &mut frontiers,
        findings: &mut findings,
        counters: &mut counters,
    };
    let mut locate = |span, source: FileBytes<'_>| locator.place_span(span, source);
    for (idx, enabled) in enabled_rules.iter().enumerate() {
        dispatch.evaluate_enabled_rule(
            Count::from(idx),
            enabled,
            &loop_ctx,
            &mut lent,
            &mut state,
            &mut locate,
        );
    }
    assert_eq!(findings.rules.len(), 3_usize);
    assert_eq!(findings.rules[0].binding, init_place);
    assert_eq!(findings.rules[1].binding, cut_place);
    assert_eq!(findings.rules[2].binding, non_cut_place);
    for outcome in &findings.rules {
        assert!(matches!(
            outcome.answer,
            RuleAnswer::Refused(FileRefusal::Unbound(_))
        ));
    }
    assert_eq!(u64::from(counters.refused), 3_u64);
    assert_eq!(frontiers.len(), 1_usize);
    assert_eq!(frontiers[0].binding, cut_place);
    assert!(matches!(
        frontiers[0].kind,
        QueuedFrontierKind::Refused(FileRefusal::Unbound(_))
    ));
}

#[test]
fn carry_outcome_for_complete_partial_and_refused_frontiers() {
    use super::service::carry_outcome;
    use crate::scan::types::ScanOutcome;
    let partials = [
        crate::scan::concepts::outcomes::types::PartialRead::catalog(
            ryo_relations::Relation::Function,
            crate::scan::errors::PartialCause::from("missing".to_owned()),
            ryo_relations::Missing::Any,
        ),
    ];
    assert_eq!(carry_outcome(None, &[]), ScanOutcome::Complete);
    assert_eq!(carry_outcome(None, &partials), ScanOutcome::Partial);
    assert_eq!(
        carry_outcome(Some(&FileRefusal::IncompleteFill), &partials),
        ScanOutcome::Refused
    );
}
