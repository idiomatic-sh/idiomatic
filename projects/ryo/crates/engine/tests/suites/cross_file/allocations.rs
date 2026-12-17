//! DHAT heap allocation suite proving `CrossFileService::receive` + `cross_file` repeat memo hit allocates strictly fewer blocks than uncached evaluation AND carried/population row scaling N=64 vs 4N=256 has O(1) allocation growth.
use crate::fake_store::Store;
use crate::program_builder::{base, col_glob_any, select_where};
use crate::project_fixture::DemoLanguagePort;
use crate::scan_builder::{DemoHost, DemoProjectTables};
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::cross_file::types::ClosedPopulations;
use ryo_engine::cross_file::types::ClosedRule;
use ryo_engine::cross_file::types::CrossFileRequest;
use ryo_engine::cross_file::types::CrossFileRun;
use ryo_engine::cross_file::types::Handover;
use ryo_engine::cross_file::types::Handovers;
use ryo_engine::cross_file::types::ProjectAuthority;
use ryo_engine::cross_file::types::ProjectInputs;
use ryo_engine::cross_file::types::ProjectRoot;
use ryo_engine::cross_file::types::RequestFile;
use ryo_engine::scan::interface::ScanPreparationServicePort as _;
use ryo_engine::scan::interface::ScanWorkersServicePort as _;
use ryo_engine::scan::interface::WorkerStateServicePort as _;
use ryo_engine::scan::types::AbsentWord;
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
use ryo_engine::scan::types::RowKeeping;
use ryo_engine::scan::types::ScanBinding;
use ryo_engine::scan::types::ScanFile;
use ryo_engine::scan::types::ScanInputs;
use ryo_engine::scan::types::ScanLanguage;
use ryo_engine::scan::types::ScanLoad;
use ryo_engine::scan::types::ScanTarget;
use ryo_engine::scan::types::SelectionNumber;
use ryo_engine::scan::types::SyntaxGate;
use ryo_engine::screen::types::ScreenRequirements;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::{ProgramAbsentWordView, ProgramSymbolsView};

use crate::walk_fixture::DemoFileProject;
use crate::{program_builder, project_fixture, scan_builder, screen_fixture, walk_fixture};
use core::fmt::Debug;
use instrumentation::Off;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::types::LanguageNaming;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, RuleEmit};
use ryo_plan::lower::types::{Plan, PlannedRule};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, NodeDemand, RuleCut, RuleSlice};
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ColumnName, Count};
use ryo_table::tables::types::WorkerShare;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];
/// Base carried population row count `N` compared against `4N`.
const BASE_CARRY_ROWS: usize = 64;
/// Four-times carried population row count `4N`.
const QUAD_CARRY_ROWS: usize = BASE_CARRY_ROWS * 4;

fn measure_cross_file<C>(
    svc: &C,
    programs: &Programs,
    reqs: &[CrossFileRequest<'_, DemoHost, DemoFileProject>],
    bindings: &[ScanBinding],
    retained: &mut ClosedPopulations<<C::Store as PackTables>::Packed>,
) -> u64
where
    C: CrossFileServicePort,
    <C::Store as PackTables>::Packed: Debug,
{
    let mut handover = svc.handover(
        ProgramSymbolsView::from(programs).0,
        AbsentWord::Known(ProgramAbsentWordView::from(programs).0),
        &[],
    );
    let before = crate::blocks();
    svc.receive(&mut handover);
    let ans = project_fixture::run(
        svc,
        CrossFileRun {
            requests: reqs,
            bindings,
            registered_work: Count::from(reqs.len()),
        },
        Handovers(vec![handover]),
        retained,
    )
    .expect("cross_file ok");
    let used = crate::blocks() - before;
    assert_eq!(ans.rules.len(), reqs.len());
    for entry in &ans.rules {
        scan_builder::assert_rows(&entry.answer, 16_usize, "16 FilePackage rows");
    }
    drop(ans);
    used
}

#[test]
fn cross_file_repeat_memo_and_closed_population_hit_allocate_fewer_blocks_than_uncached() {
    if !crate::isolated(concat!(
        module_path!(),
        "::cross_file_repeat_memo_and_closed_population_hit_allocate_fewer_blocks_than_uncached"
    )) {
        return;
    }
    let _profiler = crate::profile("cross-file/repeat-memo");

    let port = DemoLanguagePort::healthy();
    let svc = project_fixture::cross_file_service(
        port.clone(),
        ryo_engine::spread::factory::new::<Store>(Off),
        ryo_engine::rule_budget::factory::new(Off),
        Off,
    );
    let rule0 = program_builder::project_planned_rule(
        0_u32,
        vec![base(0_u32)],
        0_usize,
        "path",
        0_u32,
        &[],
    );
    let programs = program_builder::build_programs(
        &[program_builder::catalog_plan_relation(
            Relation::FilePackage,
        )],
        &[rule0],
        &KIND_NAMES,
    );

    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = DemoFileProject(scope.clone());
    let inv: Vec<FilePath> = (0..16_usize)
        .map(|idx| FilePath::from(format!("src/mod_{idx:02}.ext")))
        .collect();
    let inv_files: Vec<RequestFile<'_>> = inv
        .iter()
        .enumerate()
        .map(|(idx, path)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).expect("idx fits u32")),
            path: SourcePath::from(path.as_ref()),
            bytes: FileBytes::from(&b"fn_item"[..]),
        })
        .collect();
    let bindings = [scan_builder::make_scan_binding(0_u32)];
    let closed_rules = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let mk_req = |req_id: u32| CrossFileRequest::<DemoHost, DemoFileProject> {
        programs: &programs,
        request: RequestPlace::from(req_id),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &inv,
            scope: &scope,
            given_inventory: &given,
        },
        observe: &obs,
        rules: &closed_rules,
        inventory_files: &inv_files,
        files: &inv_files,
        hosted: &[],
    };

    let single_req = [mk_req(0_u32)];
    let dup_reqs = [mk_req(0_u32), mk_req(1_u32)];
    let mut retained = ClosedPopulations::default();

    let cold_blocks = measure_cross_file(&svc, &programs, &single_req, &bindings, &mut retained);
    let live_before_warm = crate::live_bytes();
    let warm_one_blocks =
        measure_cross_file(&svc, &programs, &single_req, &bindings, &mut retained);
    let live_after_warm_one = crate::live_bytes();
    let warm_two_blocks = measure_cross_file(&svc, &programs, &dup_reqs, &bindings, &mut retained);
    let live_after_warm_two = crate::live_bytes();

    assert_eq!(port.call_count(), 1_usize);
    assert_eq!(
        live_after_warm_one, live_before_warm,
        "warm ClosedPopulations hit must not retain heap bytes: before={live_before_warm} after={live_after_warm_one}"
    );
    assert_eq!(
        live_after_warm_two, live_before_warm,
        "repeat memoized cross_file hit must not retain heap bytes: before={live_before_warm} after={live_after_warm_two}"
    );
    assert!(
        warm_one_blocks < cold_blocks,
        "warm ClosedPopulations hit ({warm_one_blocks}) must allocate strictly fewer blocks than cold uncached evaluation ({cold_blocks})"
    );
    let marginal_memo_blocks = warm_two_blocks.saturating_sub(warm_one_blocks);
    assert!(
        marginal_memo_blocks < warm_one_blocks,
        "repeat memoized 2nd request marginal blocks ({marginal_memo_blocks}) must be strictly fewer than uncached 1st request ({warm_one_blocks})"
    );
}

fn build_split_select_programs() -> Programs {
    let fn_shape = program_builder::catalog_shape(Relation::Function);
    let all_cols: Box<[ColumnNumber]> = (0_u32..4_u32).map(ColumnNumber::from).collect();
    let steps = vec![
        base(0_u32),
        select_where(0_usize, col_glob_any("name", "fn_target")),
    ];
    let scopes = vec![StepScope::PerFile, StepScope::CrossFile];
    let crossing = vec![Crossing {
        step: StepNumber::from(0_usize),
        columns: ColumnSet(all_cols),
        keys: Vec::new(),
        bound: CrossingBound::Reachable(NodeDemand::Column {
            step: StepNumber::from(0_usize),
            column: ColumnNumber::from(0_u32),
            keys: Vec::new(),
        }),
        subject: SubjectScope::AllRows,
        shape: fn_shape.clone(),
    }];
    let planned = PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps: steps.clone(),
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(1_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![ColumnName::from("span".to_owned())],
            subject_column: ColumnNumber::from(2_u32),
        }),
        cut: RuleCut::Split(Cut {
            steps: scopes.clone(),
            crossing,
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Unsliced,
        scopes,
    };
    let relations = [program_builder::catalog_plan_relation(Relation::Function)];
    let dict_service = crate::workers::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let kind_words = program_builder::intern_kind_words(&mut dict, &KIND_NAMES);
    let ops = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let frontier = PlanInput::Frontier(FrontierPlace {
        rule: RuleOrdinal::from(0_u32),
        input: InputNumber::from(0_usize),
    });
    ops.input(&mut logical, frontier, fn_shape);
    let base_in = [frontier];
    let _n0 = ops.node(
        &mut logical,
        LogicalNode {
            call: &steps[0],
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let sel_in = [frontier];
    let n1 = ops.node(
        &mut logical,
        LogicalNode {
            call: &steps[1],
            inputs: PlanInputList(&sel_in),
            scope: StepScope::CrossFile,
        },
    );
    ops.emit(
        &mut logical,
        RuleOrdinal::from(0_u32),
        PlanNodeId::from(u32::from(n1)),
        ColumnNumber::from(2_u32),
    );
    let prepared = program_builder::prepare_service()
        .prepare(&logical, &kind_words, &mut dict)
        .expect("prepare split select");
    let plan = Plan {
        indices: [(RuleOrdinal::from(0_u32), Count::from(0_usize))]
            .into_iter()
            .collect(),
        relations: relations.to_vec(),
        rules: vec![planned],
        unplanned: Vec::new(),
    };
    let entry = program_builder::make_load_entry(
        RuleOrdinal::from(0_u32),
        prepared,
        &relations,
        StepScope::CrossFile,
    );
    let frozen = dict_service.freeze(dict);
    Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan],
        rules: vec![entry],
    })
}

fn scan_rows_into_handover(
    svc: &impl CrossFileServicePort<Store = Store, Instruments = Off>,
    programs: &Programs,
    path: SourcePath<'_>,
    bytes: &[u8],
) -> Handover<Store> {
    let scan_svc = scan_builder::scan_service(Off);
    let (reqs, conn) = (
        ScreenRequirements::for_programs(programs),
        walk_fixture::demo_connection("alpha", Off),
    );
    let linked = program_builder::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let vocabulary = crate::graph::vocabulary(&conn, Off);
    let languages = [ScanLanguage {
        vocabulary: &vocabulary,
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
    let paths = [path];
    let hosts: [DemoHost; 0] = [];
    let shared = scan_builder::prepare(&scan_svc, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: &paths,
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
        project_fixture::scan(
            &scan_svc,
            &mut scratch,
            &mut sink,
            &observe,
            &projects,
            ScanFile {
                file: FileId::from(0_u32),
                path,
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
        .expect("scan into handover ok");
    }
    scratch.close();
    handover
}

fn build_rows_bytes(row_count: usize) -> Vec<u8> {
    // Row 0 is the single matched target; rows 1..row_count cycle over a fixed 8-symbol vocabulary
    // so carried/population row and cell count scales 4x (64 vs 256 rows) independently of dictionary size.
    (0_usize..row_count)
        .map(|idx| {
            if idx == 0_usize {
                String::from("fn_target")
            } else {
                format!("fn_pool_{}", idx % 8_usize)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .into_bytes()
}

#[test]
fn cross_file_carried_population_allocations_do_not_scale_with_row_count_across_n_and_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::cross_file_carried_population_allocations_do_not_scale_with_row_count_across_n_and_4n"
    )) {
        return;
    }
    let _profiler = crate::profile("cross-file/carried-population");

    let programs = build_split_select_programs();
    let svc = project_fixture::cross_file_service(
        DemoLanguagePort::healthy(),
        ryo_engine::spread::factory::new::<Store>(Off),
        ryo_engine::rule_budget::factory::new(Off),
        Off,
    );
    let path = SourcePath::from("src/carry.ext");
    let small_bytes = build_rows_bytes(BASE_CARRY_ROWS);
    let large_bytes = build_rows_bytes(QUAD_CARRY_ROWS);
    let warm_handover = scan_rows_into_handover(&svc, &programs, path, &large_bytes);
    let small_handover = scan_rows_into_handover(&svc, &programs, path, &small_bytes);
    let large_handover = scan_rows_into_handover(&svc, &programs, path, &large_bytes);

    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = DemoFileProject(scope.clone());
    let inv = [FilePath::from("src/carry.ext".to_owned())];
    let bindings = [scan_builder::make_scan_binding(0_u32)];
    let closed = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];

    let measure = |mut handover: Handover<Store>, bytes: &[u8]| -> u64 {
        let req_files = [RequestFile::Read {
            file: FileId::from(0_u32),
            path,
            bytes: FileBytes::from(bytes),
        }];
        let reqs = [CrossFileRequest::<DemoHost, DemoFileProject> {
            programs: &programs,
            request: RequestPlace::from(0_u32),
            inputs: ProjectInputs {
                root: &root,
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: &inv,
                scope: &scope,
                given_inventory: &given,
            },
            observe: &obs,
            rules: &closed,
            inventory_files: &req_files,
            files: &req_files,
            hosted: &[],
        }];
        let mut retained = ClosedPopulations::default();
        let before = crate::blocks();
        svc.receive(&mut handover);
        let ans = project_fixture::run(
            &svc,
            CrossFileRun {
                requests: &reqs,
                bindings: &bindings,
                registered_work: Count::from(1_usize),
            },
            Handovers(vec![handover]),
            &mut retained,
        )
        .expect("cross_file carry eval ok");
        let used = crate::blocks() - before;
        scan_builder::assert_rows(&ans.rules[0].answer, 1_usize, "1 matching carried fn_000");
        drop(ans);
        used
    };

    let _warm = measure(warm_handover, &large_bytes);
    let base_blocks = measure(small_handover, &small_bytes);
    let quad_blocks = measure(large_handover, &large_bytes);

    // Any per-row or per-cell allocation bug during receive/population/evaluation would add
    // >= (4N - N) = 192 extra blocks.
    let delta = quad_blocks.saturating_sub(base_blocks);
    assert!(
        delta < u64::try_from(BASE_CARRY_ROWS / 2_usize).expect("threshold fits u64"),
        "cross_file carried-population heap blocks must not scale linearly with row count (N={BASE_CARRY_ROWS} vs 4N={QUAD_CARRY_ROWS}): base_blocks={base_blocks}, quad_blocks={quad_blocks}, delta={delta}"
    );
}

fn measure_project_relation_hit_blocks(
    programs: &Programs,
    row_count: usize,
    root_name: &str,
) -> u64 {
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = DemoFileProject(scope.clone());
    let bindings = [scan_builder::make_scan_binding(0_u32)];
    let closed_rules = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let svc = project_fixture::cross_file_service(
        DemoLanguagePort {
            rows_per_file: row_count,
            ..DemoLanguagePort::healthy()
        },
        ryo_engine::spread::factory::new::<Store>(Off),
        ryo_engine::rule_budget::factory::new(Off),
        Off,
    );
    let root = RootPath::from(root_name.to_owned());
    let inv = [
        FilePath::from("src/a.ext".to_owned()),
        FilePath::from("src/b.ext".to_owned()),
    ];
    let inv_files = [
        RequestFile::Read {
            file: FileId::from(0_u32),
            path: SourcePath::from("src/a.ext"),
            bytes: FileBytes::from(&b"fn_item"[..]),
        },
        RequestFile::Read {
            file: FileId::from(1_u32),
            path: SourcePath::from("src/b.ext"),
            bytes: FileBytes::from(&b"fn_item"[..]),
        },
    ];
    let reqs = [CrossFileRequest::<DemoHost, DemoFileProject> {
        programs,
        request: RequestPlace::from(0_u32),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &inv,
            scope: &scope,
            given_inventory: &given,
        },
        observe: &obs,
        rules: &closed_rules,
        inventory_files: &inv_files,
        files: &inv_files,
        hosted: &[],
    }];
    let mut retained = ClosedPopulations::default();
    let _cold = project_fixture::run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(Vec::new()),
        &mut retained,
    )
    .expect("cold project cross_file ok");
    let before = crate::blocks();
    let live_before = crate::live_bytes();
    let ans = project_fixture::run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(Vec::new()),
        &mut retained,
    )
    .expect("warm project cross_file ok");
    let used = crate::blocks() - before;
    scan_builder::assert_rows(&ans.rules[0].answer, 1_usize, "1 matching FilePackage row");
    drop(ans);
    let live_after = crate::live_bytes();
    assert_eq!(
        live_after, live_before,
        "warm project relation hit for {row_count} rows must not retain heap bytes: before={live_before} after={live_after}"
    );
    used
}

#[test]
fn cross_file_project_relation_hit_allocations_scale_sublinearly_across_n_and_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::cross_file_project_relation_hit_allocations_scale_sublinearly_across_n_and_4n"
    )) {
        return;
    }
    let _profiler = crate::profile("cross-file/project-relation");

    let eq_cond = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from("path".to_owned()),
            alias: SourceAlias::Unwritten,
        })),
        right: Box::new(PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from("package".to_owned()),
            alias: SourceAlias::Unwritten,
        })),
    });
    let rule = program_builder::project_planned_rule(
        0_u32,
        vec![base(0_u32), select_where(0_usize, eq_cond)],
        1_usize,
        "path",
        0_u32,
        &[],
    );
    let programs = program_builder::build_programs(
        &[program_builder::catalog_plan_relation(
            Relation::FilePackage,
        )],
        &[rule],
        &KIND_NAMES,
    );
    let base_blocks = measure_project_relation_hit_blocks(&programs, BASE_CARRY_ROWS, "/repo_n");
    let quad_blocks = measure_project_relation_hit_blocks(&programs, QUAD_CARRY_ROWS, "/repo_4n");
    // Scaling FilePackage rows 4x (64 -> 256) on a warm ClosedPopulations hit must not
    // allocate per row or per cell.
    let delta = quad_blocks.saturating_sub(base_blocks);
    assert!(
        delta < u64::try_from(BASE_CARRY_ROWS / 2_usize).expect("threshold fits u64"),
        "project relation warm evaluation blocks must not scale linearly with row count across N={BASE_CARRY_ROWS} vs 4N={QUAD_CARRY_ROWS}: base={base_blocks}, quad={quad_blocks}, delta={delta}"
    );
}
