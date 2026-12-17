//! Public contract tests for `CrossFileService`: scan handovers, deterministic renumbering, populations, budgets, memo, and points.
use crate::cross_file_fixture::{SelectiveBudget, TwoShardSpread};
use crate::fake_store::Store;
use crate::program_builder::base;
use crate::project_fixture::DemoLanguagePort;
use crate::recorder::PointLog;
use crate::rule_builder::project_cols;
use crate::scan_builder::DemoHost;
use ryo_engine::answers::interface::AnswersServicePort as _;
use ryo_engine::answers::types::AnswerWord;
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::cross_file::interface::PopulationReachServicePort as _;
use ryo_engine::cross_file::types::ClosedPopulations;
use ryo_engine::cross_file::types::ClosedRule;
use ryo_engine::cross_file::types::CrossFileAnswers;
use ryo_engine::cross_file::types::CrossFileRequest;
use ryo_engine::cross_file::types::CrossFileRun;
use ryo_engine::cross_file::types::Handovers;
use ryo_engine::cross_file::types::ProjectAuthority;
use ryo_engine::cross_file::types::ProjectInputs;
use ryo_engine::cross_file::types::ProjectReach;
use ryo_engine::cross_file::types::ProjectRoot;
use ryo_engine::cross_file::types::RequestFile;
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::scan::types::BindingPlace;
use ryo_engine::scan::types::FileBytes;
use ryo_engine::scan::types::RequestPlace;
use ryo_engine::scan::types::RowKeeping;
use ryo_engine::scan::types::RuleAnswer;
use ryo_engine::scan::types::ScanBinding;
use ryo_engine::spread::types::CrossFileJobs;

use crate::walk_fixture::DemoFileProject;
use crate::{
    cross_file_fixture as cross, program_builder as plan, project_fixture as project,
    rule_builder as rule, scan_builder as file,
};
use core::fmt::Debug;
use instrumentation::Off;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage as Message;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{Count, RowCount, RowNumber};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn extract_file_name_pairs<S>(ans: &CrossFileAnswers<S>) -> Vec<(AnswerWord, AnswerWord)>
where
    S: Tables,
    S::Packed: Debug,
{
    let RuleAnswer::Rows { rows, words, .. } = &ans.rules[0].answer else {
        panic!("expected 2 cross-file rows, got {:?}", ans.rules[0].answer);
    };
    assert_eq!(rows.rows(), RowCount::from(2_usize));
    let decoder = ryo_engine::answers::factory::new(Off);
    let dict = decoder.read(words);
    let mut pairs = Vec::new();
    for idx in 0_u32..2_u32 {
        let row = RowNumber::from(idx);
        let path = decoder.path(&dict, rows.cell(row, ColumnNumber::from(0_u32)));
        let sym = decoder.text(&dict, rows.cell(row, ColumnNumber::from(2_u32)));
        pairs.push((path, sym));
    }
    pairs
}

fn assert_cross_file_points(log: &PointLog) {
    log.assert_all_balanced();
    for point in [
        "cross_file.receive",
        "cross_file.cross_file",
        "cross_file.carry.join",
        "cross_file.last_reader.count",
        "cross_file.last_reader.release",
        "cross_file.share",
        "symbols.find",
        "cross_file.spread",
    ] {
        let (enters, leaves) = log.pair(point);
        assert!(
            enters > 0_usize && enters == leaves,
            "expected balanced non-zero enter/leave on `{point}`, got ({enters}, {leaves})"
        );
    }
}

fn build_split_programs() -> Programs {
    let fn_shape = plan::catalog_shape(Relation::Function);
    let split_rule = rule::split_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            project_cols(0_usize, &["file", "span", "name"]),
        ],
        &[0_usize],
        &[0_usize],
        &fn_shape,
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    rule::build_mixed_programs(
        &[plan::catalog_plan_relation(Relation::Function)],
        &[split_rule],
        &KIND_NAMES,
    )
}

#[test]
fn one_recorder_observes_the_scan_tree_dictionary_and_handover() {
    let log = PointLog::default();
    let service = project::cross_file_service(
        DemoLanguagePort::healthy(),
        ryo_engine::spread::factory::new::<Store>(log.clone()),
        ryo_engine::rule_budget::factory::new(log.clone()),
        log.clone(),
    );
    let programs = build_split_programs();
    let paths = [SourcePath::from("src/alpha.ext")];
    let mut handover = cross::scan_file_into_handover(
        log.clone(),
        &service,
        &programs,
        &paths,
        0_u32,
        b"fn_alpha",
    );
    service.receive(&mut handover);
    log.assert_all_balanced();
    for point in [
        "execute.scan",
        "tree.write.present",
        "symbols.intern",
        "cross_file.receive",
    ] {
        let (calls, _) = log.pair(point);
        assert!(calls > 0, "shared recorder missed {point}");
    }
}

#[test]
fn cross_file_scan_handover_worker_transfer_deterministic_order_and_points() {
    let log = PointLog::default();
    let svc = project::cross_file_service(
        DemoLanguagePort::healthy(),
        ryo_engine::spread::factory::new::<Store>(log.clone()),
        ryo_engine::rule_budget::factory::new(log.clone()),
        log.clone(),
    );
    let programs = build_split_programs();
    let paths = [
        SourcePath::from("src/alpha.ext"),
        SourcePath::from("src/beta.ext"),
    ];

    let scan_log = PointLog::default();
    let scan = |index, bytes: &[u8]| {
        cross::scan_file_into_handover(scan_log.clone(), &svc, &programs, &paths, index, bytes)
    };
    let mut hand_beta_rev = scan(1_u32, b"fn_beta");
    let mut hand_alpha_rev = scan(0_u32, b"fn_alpha");
    assert_eq!(log.pair("execute.scan"), (0, 0));
    assert_eq!(scan_log.pair("execute.scan"), (2, 2));
    assert_eq!(log.pair("symbols.intern"), (2, 2));
    svc.receive(&mut hand_beta_rev);
    svc.receive(&mut hand_alpha_rev);

    let mut hand_alpha_fwd = scan(0_u32, b"fn_alpha");
    let mut hand_beta_fwd = scan(1_u32, b"fn_beta");
    svc.receive(&mut hand_alpha_fwd);
    svc.receive(&mut hand_beta_fwd);

    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = DemoFileProject(scope.clone());
    let inv = [
        FilePath::from("src/alpha.ext".to_owned()),
        FilePath::from("src/beta.ext".to_owned()),
    ];
    let inv_files = [
        RequestFile::Read {
            file: FileId::from(0_u32),
            path: paths[0],
            bytes: FileBytes::from(&b"fn_alpha"[..]),
        },
        RequestFile::Read {
            file: FileId::from(1_u32),
            path: paths[1],
            bytes: FileBytes::from(&b"fn_beta"[..]),
        },
    ];
    let bindings = [file::make_scan_binding(0_u32)];
    let closed_rules = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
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
        rules: &closed_rules,
        inventory_files: &inv_files,
        files: &inv_files,
        hosted: &[],
    }];

    let mut retained_rev = ClosedPopulations::default();
    let ans_rev = project::run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(vec![hand_beta_rev, hand_alpha_rev]),
        &mut retained_rev,
    )
    .expect("reverse handover order succeeds");
    let mut retained_fwd = ClosedPopulations::default();
    let ans_fwd = project::run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(vec![hand_alpha_fwd, hand_beta_fwd]),
        &mut retained_fwd,
    )
    .expect("forward handover order succeeds");
    assert_eq!(
        extract_file_name_pairs(&ans_rev),
        extract_file_name_pairs(&ans_fwd),
        "reverse vs forward worker handovers must produce identical deterministic rows"
    );
    assert_cross_file_points(&log);
}

type DemoPacked = <Store as PackTables>::Packed;

fn check_receipt_budget_and_sharding(
    port: DemoLanguagePort,
    req: &CrossFileRequest<'_, DemoHost, DemoFileProject>,
    bindings: &[ScanBinding],
    retained: &mut ClosedPopulations<DemoPacked>,
) {
    let mut bad_port = DemoLanguagePort::healthy();
    bad_port.corrupt_receipt = true;
    let bad_svc = project::cross_file_service(
        bad_port,
        ryo_engine::spread::factory::new::<Store>(Off),
        ryo_engine::rule_budget::factory::new(Off),
        Off,
    );
    let mut bad_retained = ClosedPopulations::default();
    let bad_ans = project::run(
        &bad_svc,
        CrossFileRun {
            requests: std::slice::from_ref(req),
            bindings,
            registered_work: Count::from(2_usize),
        },
        Handovers(Vec::new()),
        &mut bad_retained,
    )
    .expect("corrupt receipt reports rule refusal");
    assert!(matches!(bad_ans.rules[0].answer, RuleAnswer::Refused(_)));

    let budgeted = project::cross_file_service(
        port.clone(),
        TwoShardSpread {
            expected: CrossFileJobs {
                group_count: Count::from(2_usize),
                registered_work: Count::from(128_usize),
            },
        },
        SelectiveBudget {
            exceed_rule: Some(RuleOrdinal::from(0_u32)),
            read_error: None,
        },
        Off,
    );
    let b_ans = project::run(
        &budgeted,
        CrossFileRun {
            requests: std::slice::from_ref(req),
            bindings,
            registered_work: Count::from(128_usize),
        },
        Handovers(Vec::new()),
        retained,
    )
    .expect("budgeted sharded run succeeds");
    assert_eq!(b_ans.rules[0].rule, RuleOrdinal::from(0_u32));
    assert_eq!(b_ans.rules[1].rule, RuleOrdinal::from(1_u32));
    assert!(matches!(
        b_ans.rules[0].answer,
        RuleAnswer::Refused(FileRefusal::OverBudget)
    ));
    file::assert_rows(&b_ans.rules[1].answer, 2_usize, "rule 1 fits budget");

    let mem_err = project::cross_file_service(
        port,
        ryo_engine::spread::factory::new::<Store>(Off),
        SelectiveBudget {
            exceed_rule: None,
            read_error: Some(Message::from("rss unreadable".to_owned())),
        },
        Off,
    );
    let err = project::run(
        &mem_err,
        CrossFileRun {
            requests: std::slice::from_ref(req),
            bindings,
            registered_work: Count::from(2_usize),
        },
        Handovers(Vec::new()),
        retained,
    )
    .err();
    assert_eq!(
        err,
        Some(CrossFileError::MemoryRead(Message::from(
            "rss unreadable".to_owned()
        )))
    );
}

fn build_project_pair_programs() -> Programs {
    plan::build_programs(
        &[plan::catalog_plan_relation(Relation::FilePackage)],
        &[
            plan::project_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]),
            plan::project_planned_rule(1_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]),
        ],
        &KIND_NAMES,
    )
}

#[test]
fn cross_file_closed_populations_receipt_budget_sharding_and_repeat_memo() {
    let log = PointLog::default();
    let port = DemoLanguagePort::healthy();
    let svc = project::cross_file_service(
        port.clone(),
        ryo_engine::spread::factory::new::<Store>(log.clone()),
        ryo_engine::rule_budget::factory::new(log.clone()),
        log.clone(),
    );
    let programs = build_project_pair_programs();
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = DemoFileProject(scope.clone());
    let inv = [
        FilePath::from("src/alpha.ext".to_owned()),
        FilePath::from("src/beta.ext".to_owned()),
    ];
    let mk_inputs = |root_check| ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check,
        inventory: &inv,
        scope: &scope,
        given_inventory: &given,
    };

    let refused_pop = cross::population(
        &svc,
        &obs,
        &programs,
        &[RuleOrdinal::from(0_u32)],
        mk_inputs(ProjectRoot::Refused(Message::from("no root".to_owned()))),
    );
    assert_eq!(
        refused_pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );

    let inv_files = [
        RequestFile::Read {
            file: FileId::from(0_u32),
            path: SourcePath::from("src/alpha.ext"),
            bytes: FileBytes::from(&b"a"[..]),
        },
        RequestFile::Read {
            file: FileId::from(1_u32),
            path: SourcePath::from("src/beta.ext"),
            bytes: FileBytes::from(&b"b"[..]),
        },
    ];
    let bindings = [
        file::make_scan_binding(0_u32),
        file::make_scan_binding(1_u32),
    ];
    let closed_pair = [
        ClosedRule {
            binding: BindingPlace(Count::from(0_usize)),
            rule: RuleOrdinal::from(0_u32),
            rows: RowKeeping::EveryRow,
        },
        ClosedRule {
            binding: BindingPlace(Count::from(1_usize)),
            rule: RuleOrdinal::from(1_u32),
            rows: RowKeeping::EveryRow,
        },
    ];
    let mk_req = |place| CrossFileRequest::<DemoHost, DemoFileProject> {
        programs: &programs,
        request: RequestPlace::from(place),
        inputs: mk_inputs(ProjectRoot::Usable),
        observe: &obs,
        rules: &closed_pair,
        inventory_files: &inv_files,
        files: &inv_files,
        hosted: &[],
    };
    let dup_reqs = [mk_req(0_u32), mk_req(1_u32)];
    let mut retained = ClosedPopulations::default();
    let ans = project::run(
        &svc,
        CrossFileRun {
            requests: &dup_reqs,
            bindings: &bindings,
            registered_work: Count::from(4_usize),
        },
        Handovers(Vec::new()),
        &mut retained,
    )
    .expect("duplicate cross_file requests succeed");
    assert_eq!(ans.rules.len(), 4_usize);
    assert_eq!(port.call_count(), 1_usize);
    assert_eq!(ans.dependencies.len(), 2_usize);
    for entry in &ans.rules {
        file::assert_rows(&entry.answer, 2_usize, "FilePackage row count");
    }
    let (prior_enters, prior_leaves) = log.pair("cross_file.repeats.prior");
    assert!(prior_enters > 0_usize && prior_enters == prior_leaves);
    assert!(
        log.count_sum("cross_file.repeats.prior", "rows_out") > 0_u64,
        "repeat memo check must record at least one actual hit (rows_out > 0)"
    );

    check_receipt_budget_and_sharding(port, &dup_reqs[0], &bindings, &mut retained);
    log.assert_all_balanced();
}

fn run_single_project_request<C>(
    svc: &C,
    req: &CrossFileRequest<'_, DemoHost, DemoFileProject>,
    bindings: &[ScanBinding],
    retained: &mut ClosedPopulations<<C::Store as PackTables>::Packed>,
) where
    C: CrossFileServicePort,
    <C::Store as PackTables>::Packed: Debug,
{
    let reqs = [CrossFileRequest {
        programs: req.programs,
        request: req.request,
        inputs: ProjectInputs {
            root: req.inputs.root,
            authority: req.inputs.authority,
            root_check: req.inputs.root_check.clone(),
            inventory: req.inputs.inventory,
            scope: req.inputs.scope,
            given_inventory: req.inputs.given_inventory,
        },
        observe: req.observe,
        rules: req.rules,
        inventory_files: req.inventory_files,
        files: req.files,
        hosted: req.hosted,
    }];
    let _ans = project::run(
        svc,
        CrossFileRun {
            requests: &reqs,
            bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(Vec::new()),
        retained,
    )
    .expect("single project cross_file request succeeds");
}

#[test]
fn cross_file_seventy_distinct_populations_in_one_call_succeed_and_promote_lru() {
    let port = DemoLanguagePort::healthy();
    let svc = project::cross_file_service(
        port.clone(),
        ryo_engine::spread::factory::new::<Store>(Off),
        ryo_engine::rule_budget::factory::new(Off),
        Off,
    );
    let rule = plan::project_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]);
    let programs = plan::build_programs(
        &[plan::catalog_plan_relation(Relation::FilePackage)],
        &[rule],
        &KIND_NAMES,
    );
    let (scope, given) = (
        ProjectSearchScope::Undeclared,
        GivenProjectInventory::default(),
    );
    let obs = DemoFileProject(scope.clone());
    let bindings = [file::make_scan_binding(0_u32)];
    let closed_rules = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];

    // 70 distinct roots (> CLOSED_POPULATION_LIMIT = 64) in a SINGLE cross_file call.
    let roots: Vec<RootPath> = (0_usize..70_usize)
        .map(|idx| RootPath::from(format!("/repo_{idx:03}")))
        .collect();
    let inv = [FilePath::from("src/only.ext".to_owned())];
    let inv_files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("src/only.ext"),
        bytes: FileBytes::from(&b"a"[..]),
    }];
    let reqs: Vec<CrossFileRequest<'_, DemoHost, DemoFileProject>> = roots
        .iter()
        .enumerate()
        .map(|(idx, root)| CrossFileRequest {
            programs: &programs,
            request: RequestPlace::from(u32::try_from(idx).expect("idx fits u32")),
            inputs: ProjectInputs {
                root,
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
        })
        .collect();

    let mut retained = ClosedPopulations::default();
    let ans = project::run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(reqs.len()),
        },
        Handovers(Vec::new()),
        &mut retained,
    )
    .expect("70 distinct populations in one cross_file call must succeed");

    assert_eq!(ans.rules.len(), 70_usize);
    assert_eq!(port.call_count(), 70_usize);
    for (idx, entry) in ans.rules.iter().enumerate() {
        file::assert_rows(
            &entry.answer,
            1_usize,
            &format!("request {idx} must not suffer missing population refusal"),
        );
    }

    // Verify LRU promotion on hit: reqs[6] is the oldest remaining entry (6..70); hitting it
    // promotes it to MRU so inserting reqs[0] evicts reqs[7], NOT reqs[6].
    let calls_before_hit = port.call_count();
    run_single_project_request(&svc, &reqs[6], &bindings, &mut retained);
    assert_eq!(
        port.call_count(),
        calls_before_hit,
        "reqs[6] must be a cache hit"
    );
    run_single_project_request(&svc, &reqs[0], &bindings, &mut retained);
    assert_eq!(port.call_count(), calls_before_hit + 1_usize);
    run_single_project_request(&svc, &reqs[6], &bindings, &mut retained);
    assert_eq!(
        port.call_count(),
        calls_before_hit + 1_usize,
        "promoted reqs[6] must survive eviction"
    );
    run_single_project_request(&svc, &reqs[7], &bindings, &mut retained);
    assert_eq!(
        port.call_count(),
        calls_before_hit + 2_usize,
        "cold reqs[7] must have been evicted"
    );
}

fn decode_module_identity_rows<S>(
    answer: &RuleAnswer<S>,
) -> Vec<(String, String, String, String, String)>
where
    S: Tables,
{
    let RuleAnswer::Rows { rows, words, .. } = answer else {
        panic!("expected ModuleIdentity rows, got {answer:?}");
    };
    let row_count = usize::from(rows.rows());
    let decoder = ryo_engine::answers::factory::new(Off);
    let dict = decoder.read(words);
    let mut decoded = Vec::with_capacity(row_count);
    for idx in 0_usize..row_count {
        let row = RowNumber::from(u32::try_from(idx).expect("row fits u32"));
        let unwrap_known = |word: AnswerWord, label: &str| match word {
            AnswerWord::Known(text) => text.as_ref().to_owned(),
            AnswerWord::Unknown => panic!("{label} on row {idx} must not be NULL/Unknown"),
        };
        decoded.push((
            unwrap_known(
                decoder.path(&dict, rows.cell(row, ColumnNumber::from(0_u32))),
                "file",
            ),
            unwrap_known(
                decoder.text(&dict, rows.cell(row, ColumnNumber::from(1_u32))),
                "path",
            ),
            unwrap_known(
                decoder.text(&dict, rows.cell(row, ColumnNumber::from(2_u32))),
                "module_name",
            ),
            unwrap_known(
                decoder.text(&dict, rows.cell(row, ColumnNumber::from(3_u32))),
                "package_name",
            ),
            unwrap_known(
                decoder.text(&dict, rows.cell(row, ColumnNumber::from(4_u32))),
                "package_root_name",
            ),
        ));
    }
    decoded.sort();
    decoded
}

#[test]
fn cross_file_empty_handovers_decodes_project_symbol_text_without_null_collision() {
    let port = DemoLanguagePort::healthy();
    let svc = project::cross_file_service(
        port,
        ryo_engine::spread::factory::new::<Store>(Off),
        ryo_engine::rule_budget::factory::new(Off),
        Off,
    );
    let rule = plan::project_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "file", 0_u32, &[]);
    let programs = plan::build_programs(
        &[plan::catalog_plan_relation(Relation::ModuleIdentity)],
        &[rule],
        &KIND_NAMES,
    );
    let (root, scope, given) = (
        RootPath::from("/repo".to_owned()),
        ProjectSearchScope::Undeclared,
        GivenProjectInventory::default(),
    );
    let obs = DemoFileProject(scope.clone());
    let inv = [
        FilePath::from("src/alpha.ext".to_owned()),
        FilePath::from("src/beta.ext".to_owned()),
    ];
    let inv_files = [
        RequestFile::Read {
            file: FileId::from(0_u32),
            path: SourcePath::from("src/alpha.ext"),
            bytes: FileBytes::from(&b"a"[..]),
        },
        RequestFile::Read {
            file: FileId::from(1_u32),
            path: SourcePath::from("src/beta.ext"),
            bytes: FileBytes::from(&b"b"[..]),
        },
    ];
    let bindings = [file::make_scan_binding(0_u32)];
    let closed_rules = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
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
        rules: &closed_rules,
        inventory_files: &inv_files,
        files: &inv_files,
        hosted: &[],
    }];
    let mut retained = ClosedPopulations::default();
    let ans = project::run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(Vec::new()),
        &mut retained,
    )
    .expect("empty handovers cross_file succeeds");

    let decoded = decode_module_identity_rows(&ans.rules[0].answer);
    assert_eq!(
        decoded,
        vec![
            (
                "src/alpha.ext".to_owned(),
                "pkg.alpha.ext".to_owned(),
                "alpha.ext".to_owned(),
                "demo_pkg".to_owned(),
                "demo_root".to_owned(),
            ),
            (
                "src/beta.ext".to_owned(),
                "pkg.beta.ext".to_owned(),
                "beta.ext".to_owned(),
                "demo_pkg".to_owned(),
                "demo_root".to_owned(),
            ),
        ]
    );
}
