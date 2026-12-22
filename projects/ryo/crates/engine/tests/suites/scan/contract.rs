//! Public contract tests for `ScanService`: local answers, exact fast path, syntax gate, host tables, faults, carry, and partials.
use crate::fake_store::Store;
use crate::graph;
use crate::program_factory::{base, col_glob_any, select_where};
use crate::recorder::PointLog;
use crate::rule_factory::{SplitEmit, antijoin_on, col_ne_text, project_cols};
use crate::scan_factory::{DemoHost, DemoProjectTables, RecordingSink};
use crate::scan_harness::{LargeTextHost, ScanHarnessSpec};
use crate::store_recorder::{CrossingSnapshot, Crossings};
use crate::subject::answers::interface::AnswersServicePort as _;
use crate::subject::answers::types::{AnswerText, AnswerWord, RowKeeping};
use crate::subject::scan::errors::{FileRefusal, ProviderFault};
use crate::subject::scan::interface::{
    ScanPreparationServicePort as _, ScanServicePort, ScanSessionServicePort as _,
    ScanWorkersServicePort as _, WorkerStateServicePort as _,
};
use crate::subject::scan::types::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, InputReadFailure, JobRules, ManifestRole, ProjectNotes, RuleAnswer,
    RuleCount, ScanInputs, ScanLanguage, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::subject::screen::types::ScreenRequirements;
use crate::walk_fixture::DemoFileProject;
use crate::{
    program_factory as plan, rule_factory as rule, scan_factory as file, scan_harness as scan,
    screen_fixture as screen, walk_fixture as walk,
};
use core::fmt::Debug;
use instrumentation::Off;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::HostedNumber;
use ryo_plan::expansion::types::{PlanRelation, RelationSource};
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{Count, RowCount, RowNumber};
use ryo_table::tables::types::WorkerShare;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn assert_provider_fault<A>(answer: &RuleAnswer<A>, expected: ProviderFault)
where
    A: Debug,
{
    match answer {
        RuleAnswer::Refused(FileRefusal::Provider { fault, .. }) => assert_eq!(*fault, expected),
        RuleAnswer::Refused(FileRefusal::Operator(OperatorFault::Fill(msg))) => {
            assert!(
                msg.as_ref().contains(&expected.to_string()),
                "expected `{expected}` in `{}`",
                msg.as_ref()
            );
        }
        RuleAnswer::Empty { .. }
        | RuleAnswer::Refused(_)
        | RuleAnswer::Rows { .. }
        | RuleAnswer::SyntaxRejected => panic!("expected {expected:?}, got {answer:?}"),
    }
}

fn assert_scan_points(log: &PointLog) {
    log.assert_all_balanced();
    for point in [
        "execute.share",
        "execute.open",
        "execute.scan",
        "execute.scan.demand",
        "execute.scan.contents",
        "execute.scan.fill",
        "execute.scan.checks",
        "execute.scan.evaluation",
        "execute.rule.evaluate",
        "execute.scan.publish",
        "symbols.intern",
        "tree.write.present",
    ] {
        let (enters, leaves) = log.pair(point);
        assert!(
            enters > 0_usize && enters == leaves,
            "expected balanced non-zero enter/leave on `{point}`, got ({enters}, {leaves})"
        );
    }
}

fn build_local_programs() -> Programs {
    // Rule 0 (B4 Option A): pure identity-preserving Project over Function certifies ExactCandidate.
    let rule_exact = plan::local_planned_rule(
        0_u32,
        vec![base(1_u32), project_cols(0_usize, &["file", "span", "id"])],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    // Rule 1 (C3a): exhaustively-captured filtering Select over unique-key Function certifies ExactCandidate.
    let rule_select = plan::local_planned_rule(
        1_u32,
        vec![
            base(1_u32),
            select_where(0_usize, col_glob_any("name", "target_fn")),
            project_cols(1_usize, &["file", "span", "id"]),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    // Rule 2: syntax-tree word clause keeps PositionWords projected and skips absent files.
    let rule_tree_skip = plan::local_planned_rule(
        2_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "absent_kw")),
        ],
        1_usize,
        "file",
        0_u32,
        &[],
    );
    let rule_func =
        plan::local_planned_rule(3_u32, vec![base(1_u32)], 0_usize, "file", 2_u32, &["span"]);
    plan::build_programs(
        &[
            plan::catalog_plan_relation(Relation::SyntaxTree),
            plan::catalog_plan_relation(Relation::Function),
        ],
        &[rule_exact, rule_select, rule_tree_skip, rule_func],
        &KIND_NAMES,
    )
}

fn assert_reader_lifecycle(log: &PointLog, walks: usize) {
    assert_eq!(log.pair("language.open"), (1, 1));
    assert_eq!(log.pair("language.open.layer"), (1, 1));
    assert_eq!(log.pair("language.walk"), (walks, walks));
}

#[test]
fn scan_local_answers_row_keeping_exact_fast_path_and_balanced_points() {
    let log = PointLog::default();
    let programs = build_local_programs();
    let paths = [
        SourcePath::from("src/alpha.ext"),
        SourcePath::from("src/dup_funcs.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree, Relation::Function],
        offered_relations: &[Relation::SyntaxTree, Relation::Function],
        rule_count: 4_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        assert_eq!(session.places.len(), 4_usize);
        assert_reader_lifecycle(&log, 0);
        let places = [
            session.places[0],
            session.places[1],
            session.places[2],
            session.places[3],
        ];
        let enabled_alpha = [
            scan::enabled_rule(
                places[0],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
            scan::enabled_rule(
                places[1],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
            scan::enabled_rule(
                places[2],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
            scan::enabled_rule(
                places[3],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
        ];
        let (res_alpha, answers_alpha) = session.scan_claimed(
            0_u32,
            b"target_fn helper_fn",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &enabled_alpha,
            ProjectNotes::Unwanted,
        );
        res_alpha.status.expect("alpha scan ok");
        assert_eq!(log.pair("execute.facts.fill"), (1, 1));
        assert_eq!(res_alpha.counters.certified, RuleCount::from(2_u64));
        file::assert_rows(&answers_alpha.rules[0].answer, 2_usize, "certified rule 0");
        file::assert_rows(&answers_alpha.rules[1].answer, 1_usize, "select rule 1");
        assert!(matches!(
            answers_alpha.rules[2].answer,
            RuleAnswer::Empty { .. }
        ));
        file::assert_rows(&answers_alpha.rules[3].answer, 2_usize, "function rule 3");

        let enabled_dup = [
            scan::enabled_rule(
                places[3],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
            scan::enabled_rule(
                places[3],
                SyntaxGate::AcceptedOnly,
                RowKeeping::OnePerKey,
                1_u32,
            ),
        ];
        let (res_dup, answers_dup) = session.scan_claimed(
            1_u32,
            b"dup_fn",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &enabled_dup,
            ProjectNotes::Unwanted,
        );
        res_dup.status.expect("dup scan ok");
        // Both files must visit the same opened reader and reuse its two dictionary layers.
        assert_reader_lifecycle(&log, 2);
        // Both row policies share one provider fill on the second file.
        assert_eq!(log.pair("execute.facts.fill"), (2, 2));
        file::assert_rows(&answers_dup.rules[0].answer, 2_usize, "EveryRow keeps both");
        file::assert_rows(
            &answers_dup.rules[1].answer,
            1_usize,
            "OnePerKey deduplicates",
        );
    });
    assert_scan_points(&log);
}

#[test]
fn active_prefix_uses_the_scan_recorder_on_the_selected_tree() {
    let log = PointLog::default();
    let rule = plan::local_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            select_where(0_usize, rule::col_eq_text("kind", "function")),
            project_cols(1_usize, &["file", "span", "id"]),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    let programs = plan::build_programs(
        &[plan::catalog_plan_relation(Relation::SyntaxTree)],
        &[rule],
        &KIND_NAMES,
    );
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree],
        offered_relations: &[Relation::SyntaxTree],
        rule_count: 1_usize,
        unclaimed_count: 0_usize,
        paths: &[SourcePath::from("src/mixed.ext")],
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled = [scan::enabled_rule(
            session.places[0],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        )];
        let (scan, answers) = session.scan_claimed(
            0_u32,
            b"target_fn call_skip helper_fn",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        scan.status.expect("mixed-kind scan");
        file::assert_rows(&answers.rules[0].answer, 2_usize, "only function nodes");
    });
    assert_eq!(
        log.pair("ryo_operators::run::concepts::prefix_eval::service::run_active_pass"),
        (1, 1)
    );
    log.assert_all_balanced();
}

#[test]
fn scan_syntax_gate_partial_read_and_provider_faults() {
    let log = PointLog::default();
    let rule_func =
        plan::local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "file", 2_u32, &["span"]);
    let programs = plan::build_programs(
        &[plan::catalog_plan_relation(Relation::Function)],
        &[rule_func],
        &KIND_NAMES,
    );
    let paths = [
        SourcePath::from("src/syntax_err.ext"),
        SourcePath::from("src/partial_fill.ext"),
        SourcePath::from("src/fault_span.ext"),
        SourcePath::from("src/fault_file.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::Function],
        offered_relations: &[Relation::Function],
        rule_count: 1_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let place = session.places[0];
        let gate_rules = [
            scan::enabled_rule(place, SyntaxGate::AcceptedOnly, RowKeeping::EveryRow, 0_u32),
            scan::enabled_rule(place, SyntaxGate::AnySyntax, RowKeeping::EveryRow, 1_u32),
        ];
        let (gate_res, gate_ans) = session.scan_claimed(
            0_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &gate_rules,
            ProjectNotes::Unwanted,
        );
        gate_res.status.expect("syntax err scan ok");
        assert!(matches!(
            gate_ans.rules[0].answer,
            RuleAnswer::SyntaxRejected
        ));
        file::assert_rows(&gate_ans.rules[1].answer, 1_usize, "AnySyntax runs");

        let one_rule = [scan::enabled_rule(
            place,
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        )];
        let (partial_res, partial_ans) = session.scan_claimed(
            1_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &one_rule,
            ProjectNotes::Unwanted,
        );
        partial_res.status.expect("partial scan ok");
        let RuleAnswer::Rows { rows, partial, .. } = &partial_ans.rules[0].answer else {
            panic!("expected Rows with partial read");
        };
        assert_eq!(rows.rows(), RowCount::from(1_usize));
        assert_ne!(partial.as_slice(), []);

        let (span_res, span_ans) = session.scan_claimed(
            2_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &one_rule,
            ProjectNotes::Unwanted,
        );
        span_res.status.expect("fault span scan ok");
        assert_provider_fault(&span_ans.rules[0].answer, ProviderFault::SpanOutsideFile);

        let (file_res, file_ans) = session.scan_claimed(
            3_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            SelectionNumber::from(0_u32),
            &one_rule,
            ProjectNotes::Unwanted,
        );
        file_res.status.expect("fault file scan ok");
        assert_provider_fault(&file_ans.rules[0].answer, ProviderFault::FileNotVisited);
    });
    log.assert_all_balanced();
}

fn build_host_and_carry_programs() -> Programs {
    let relations = [
        plan::catalog_plan_relation(Relation::FilesystemFile),
        plan::catalog_plan_relation(Relation::FilesystemExecutable),
        plan::catalog_plan_relation(Relation::FilesystemReadFailure),
        plan::catalog_plan_relation(Relation::FilesystemLineCount),
        plan::catalog_plan_relation(Relation::Function),
    ];
    let fn_shape = plan::catalog_shape(Relation::Function);
    let rules = [
        plan::local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]),
        plan::local_planned_rule(1_u32, vec![base(1_u32)], 0_usize, "path", 0_u32, &[]),
        plan::local_planned_rule(2_u32, vec![base(2_u32)], 0_usize, "path", 0_u32, &[]),
        plan::local_planned_rule(3_u32, vec![base(3_u32)], 0_usize, "path", 0_u32, &[]),
        rule::split_planned_rule(
            4_u32,
            vec![base(4_u32), project_cols(0_usize, &["file", "name"])],
            &[0_usize],
            &[0_usize],
            &fn_shape,
            SplitEmit {
                step: 1_usize,
                subject: "file",
                subject_col: 0_u32,
                key_cols: &[],
            },
        ),
    ];
    rule::build_mixed_programs(&relations, &rules, &KIND_NAMES)
}

#[test]
fn scan_host_tables_and_cross_file_carry_streaming() {
    let log = PointLog::default();
    let programs = build_host_and_carry_programs();
    let paths = [
        SourcePath::from("src/exec.ext"),
        SourcePath::from("src/missing.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[
            Relation::FilesystemFile,
            Relation::FilesystemExecutable,
            Relation::FilesystemReadFailure,
            Relation::FilesystemLineCount,
            Relation::Function,
        ],
        offered_relations: &[Relation::Function],
        rule_count: 5_usize,
        unclaimed_count: 4_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled_all: [EnabledRule; 5] = core::array::from_fn(|idx| {
            scan::enabled_rule(
                session.places[idx],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            )
        });
        let (avail_res, avail) = session.scan_claimed(
            0_u32,
            b"fn_a\nfn_b\nfn_c",
            ExecutablePermission::Executable,
            SelectionNumber::from(0_u32),
            &enabled_all,
            ProjectNotes::Wanted {
                manifest: ManifestRole::Manifest,
            },
        );
        avail_res.status.expect("available host + carry scan ok");
        for idx in [0_usize, 1_usize, 3_usize] {
            file::assert_rows(&avail.rules[idx].answer, 1_usize, "available host rule");
        }
        assert!(matches!(avail.rules[2].answer, RuleAnswer::Empty { .. }));
        assert!(session.sink.carried_blocks >= 1_usize && session.sink.frontiers >= 1_usize);
        assert_eq!(
            (session.sink.notes, session.sink.manifests),
            (1_usize, 1_usize)
        );
        let (manifest_file, text) = session
            .sink
            .last_manifest
            .as_ref()
            .expect("requested manifest");
        assert_eq!(*manifest_file, FileId::from(0));
        assert_eq!(text.as_ref(), "fn_a\nfn_b\nfn_c");

        assert_eq!(log.pair("execute.rule.frontier"), (1, 1));
        assert_eq!(log.outcomes("execute.rule.carry"), ["complete"]);
        assert_eq!(log.pair("execute.rule.reachable_partials"), (0, 0));
        assert_eq!(log.pair("execute.rule.covered_empty"), (0, 0));
        // A materialized empty read-failure relation is distinct from a missing emit table.
        assert!(log.pair("execute.rule.locate").0 > 0);
        assert_eq!(log.outcomes("execute.rule.locate"), Vec::<&str>::new());
        let missing_err = InputReadFailure::from("not found".to_owned());
        let (miss_res, missing) = session.scan_with_read(
            1_u32,
            FileLanguage::Unclaimed,
            FileRead::Missing(&missing_err),
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: &enabled_all[0..4],
            },
            ProjectNotes::Unwanted,
            Err(&missing_err),
        );
        miss_res.status.expect("missing file scan ok");
        file::assert_rows(&missing.rules[2].answer, 1_usize, "read-failure on Missing");
        for idx in [0_usize, 1_usize, 3_usize] {
            let RuleAnswer::Empty { partial } = &missing.rules[idx].answer else {
                panic!("missing host rule {idx} expected Empty with partial");
            };
            assert_ne!(partial.as_slice(), []);
        }
    });
    log.assert_all_balanced();
}

fn build_crossing_programs() -> Programs {
    let rule_cert = plan::local_planned_rule(
        0_u32,
        vec![base(1_u32), project_cols(0_usize, &["file", "span", "id"])],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    let rule_owned = plan::local_planned_rule(
        1_u32,
        vec![
            base(1_u32),
            project_cols(0_usize, &["file", "name"]),
            select_where(
                1_usize,
                rule::expr_and(
                    rule::col_eq_text("name", "fn_000"),
                    col_ne_text("name", "fn_000"),
                ),
            ),
        ],
        2_usize,
        "file",
        0_u32,
        &[],
    );
    let rule_tree_skip = plan::local_planned_rule(
        2_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "absent_kw")),
        ],
        1_usize,
        "file",
        0_u32,
        &[],
    );
    plan::build_programs(
        &[
            plan::catalog_plan_relation(Relation::SyntaxTree),
            plan::catalog_plan_relation(Relation::Function),
        ],
        &[rule_cert, rule_owned, rule_tree_skip],
        &KIND_NAMES,
    )
}

fn assert_crossing_snapshot(snap: CrossingSnapshot, row_count: usize) {
    assert_eq!(
        snap.owned_cell, 0_usize,
        "ScanService must never issue scalar owned_cell reads (got {})",
        snap.owned_cell
    );
    assert_eq!(
        snap.fact_cell, 0_usize,
        "ScanService must never issue scalar fact_cell reads (got {})",
        snap.fact_cell
    );
    assert_eq!(
        snap.raw_columns, 4_usize,
        "4 raw columns validated on Function"
    );
    assert_eq!(snap.set_calls, 1_usize, "1 gather/append call for Project");
    assert_eq!(
        snap.gathered_cells,
        2_usize * row_count,
        "Project gathers exactly 2*N cells"
    );
    assert_eq!(
        snap.owned_at, 2_usize,
        "indexed Select probes fn_000 (row 0) and reads its owned name cell for both conjuncts"
    );
    assert_eq!(
        snap.fact_at,
        9_usize * row_count + 2_usize,
        "exact fact_at crossings must equal cells read (including FactMatching + FactColumnMatches screen check)"
    );
}

fn scan_crossing_file<'a, S>(
    service: &'a S,
    scratch: &mut S::Scratch<'a>,
    crossings: &Crossings,
    file_idx: u32,
    path: SourcePath<'_>,
    row_count: usize,
    enabled: &[EnabledRule],
) -> CrossingSnapshot
where
    S: ScanServicePort<
            Instruments = Off,
            Host = DemoHost,
            Project = DemoProjectTables,
            Store = Store<Crossings>,
        >,
{
    let observe = DemoFileProject(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [DemoProjectTables; 0] = [];
    let mut sink = RecordingSink::default();
    let src: String = (0_usize..row_count)
        .map(|idx| format!("fn_{idx:03}"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut answers = FileAnswers::default();
    crossings.reset();
    let outcome = file::bind(service, &projects, &observe, &mut sink, scratch).scan(
        file::make_scan_file(
            (FileId::from(file_idx), path),
            FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            FileRead::Available {
                bytes: FileBytes::from(src.as_bytes()),
                executable: ExecutablePermission::NotExecutable,
            },
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: enabled,
            },
            ProjectNotes::Unwanted,
            Ok(ExecutablePermission::NotExecutable),
            &root,
        ),
        &mut answers,
    );
    outcome.status.expect("crossing scan ok");
    let snap = crossings.snapshot();
    assert_eq!(outcome.counters.certified, RuleCount::from(1_u64));
    file::assert_rows(&answers.rules[0].answer, row_count, "certified rows");
    assert!(matches!(answers.rules[1].answer, RuleAnswer::Empty { .. }));
    assert_crossing_snapshot(snap, row_count);
    snap
}

#[test]
fn scan_crossings_equal_the_cells_read() {
    let crossings = Crossings::default();
    let service = file::scan_service_with(Off, Store::new(crossings.clone()));
    let programs = build_crossing_programs();
    let reqs = ScreenRequirements::for_programs(&programs);
    let conn = walk::demo_connection("alpha", Off);
    let linked = plan::linked_language(
        "alpha",
        &KIND_NAMES,
        &[Relation::SyntaxTree, Relation::Function],
    );
    let offers = [
        screen::available_offer(Relation::SyntaxTree),
        screen::available_offer(Relation::Function),
    ];
    let (kinds, fields) = (screen::demo_kinds(), screen::demo_fields());
    let screen_lang = screen::screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        vocabulary: &graph::vocabulary(&conn, Off),
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [
        file::make_scan_binding(0_u32),
        file::make_scan_binding(1_u32),
        file::make_scan_binding(2_u32),
    ];
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
        BindingPlace(Count::from(2_usize)),
    ];
    let targets = [ScanTarget {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        bindings: &places,
    }];
    let paths = [
        SourcePath::from("src/cross_n.ext"),
        SourcePath::from("src/cross_4n.ext"),
    ];
    let hosts: [DemoHost; 0] = [];
    let shared = file::prepare(&service, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: &paths,
    });
    let mut scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let enabled = [
        scan::enabled_rule(
            places[0],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        ),
        scan::enabled_rule(
            places[1],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        ),
        scan::enabled_rule(
            places[2],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        ),
    ];

    let small_snap = scan_crossing_file(
        &service,
        &mut scratch,
        &crossings,
        0_u32,
        paths[0],
        16_usize,
        &enabled,
    );
    let large_snap = scan_crossing_file(
        &service,
        &mut scratch,
        &crossings,
        1_u32,
        paths[1],
        64_usize,
        &enabled,
    );
    scratch.close();
    assert_eq!(
        large_snap.gathered_cells,
        4_usize * small_snap.gathered_cells
    );
}

fn filesystem_line_programs() -> Programs {
    let relations = [plan::catalog_plan_relation(Relation::FilesystemLine)];
    let rules = [
        // Rule 0: emit all lines of filesystem.line
        plan::local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "file", 0_u32, &["span"]),
        // Rule 1: filter filesystem.line by text glob "*needle*"
        plan::local_planned_rule(
            1_u32,
            vec![
                base(0_u32),
                select_where(0_usize, col_glob_any("text", "*needle*")),
            ],
            1_usize,
            "file",
            0_u32,
            &["span"],
        ),
    ];
    plan::build_programs(&relations, &rules, &KIND_NAMES)
}

#[test]
fn scan_filesystem_line_on_demand_end_to_end() {
    let log = PointLog::default();
    let programs = filesystem_line_programs();
    let paths = [
        SourcePath::from("src/lines.txt"),
        SourcePath::from("src/empty.txt"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::FilesystemLine],
        offered_relations: &[],
        rule_count: 2_usize,
        unclaimed_count: 2_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        assert_eq!(session.places.len(), 2_usize);
        let enabled = [
            scan::enabled_rule(
                session.places[0],
                SyntaxGate::AnySyntax,
                RowKeeping::EveryRow,
                0_u32,
            ),
            scan::enabled_rule(
                session.places[1],
                SyntaxGate::AnySyntax,
                RowKeeping::EveryRow,
                0_u32,
            ),
        ];
        // Mixed LF, CRLF, and final line without trailing newline.
        let content = b"first line\nsecond needle line\r\nthird line";
        let perm = ExecutablePermission::NotExecutable;
        let (res, ans) = session.scan_with_read(
            0_u32,
            FileLanguage::Unclaimed,
            FileRead::Available {
                bytes: FileBytes::from(&content[..]),
                executable: perm,
            },
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: &enabled,
            },
            ProjectNotes::Unwanted,
            Ok(perm),
        );
        res.status.expect("filesystem.line scan ok");
        file::assert_rows(&ans.rules[0].answer, 3_usize, "all 3 lines");
        file::assert_rows(&ans.rules[1].answer, 1_usize, "1 matching needle line");

        let RuleAnswer::Rows { rows, words, .. } = &ans.rules[1].answer else {
            panic!("expected Rows for rule 1");
        };
        let reader = crate::subject::answers::factory::new(Off);
        let dict = reader.read(words);
        let rn = RowNumber::from(0_u32);
        assert_eq!(u64::from(rows.cell(rn, 1_u32.into())), 2_u64);
        let span = u64::from(rows.cell(rn, 2_u32.into()));
        assert_eq!(span >> 32_u32, 11_u64);
        assert_eq!(span & u64::from(u32::MAX), 29_u64);
        assert_eq!(
            reader.text(&dict, rows.cell(rn, 3_u32.into())),
            AnswerWord::Known(AnswerText::from("second needle line".to_owned()))
        );

        // Empty file yields 0 rows for both rules.
        let (empty_res, empty_ans) = session.scan_with_read(
            1_u32,
            FileLanguage::Unclaimed,
            FileRead::Available {
                bytes: FileBytes::from(&b""[..]),
                executable: perm,
            },
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: &enabled,
            },
            ProjectNotes::Unwanted,
            Ok(perm),
        );
        empty_res.status.expect("empty file scan ok");
        assert!(matches!(
            empty_ans.rules[0].answer,
            RuleAnswer::Empty { .. }
        ));
        assert!(matches!(
            empty_ans.rules[1].answer,
            RuleAnswer::Empty { .. }
        ));
    });
    log.assert_all_balanced();
}

fn unclaimed_antijoin_programs() -> Programs {
    let relations = [
        plan::catalog_plan_relation(Relation::FilesystemLine),
        plan::catalog_plan_relation(Relation::Function),
    ];
    let rule_func =
        plan::local_planned_rule(0_u32, vec![base(1_u32)], 0_usize, "file", 2_u32, &["span"]);
    let rule_antijoin = plan::local_planned_rule(
        1_u32,
        vec![
            base(0_u32),
            base(1_u32),
            antijoin_on(0_usize, 1_usize, "file"),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    plan::build_programs(&relations, &[rule_func, rule_antijoin], &KIND_NAMES)
}

#[test]
fn scan_unclaimed_file_with_language_filled_and_antijoin_rules_has_zero_missing_input() {
    let log = PointLog::default();
    let programs = unclaimed_antijoin_programs();
    let paths = [
        SourcePath::from("README.md"),
        SourcePath::from("src/lib.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::FilesystemLine, Relation::Function],
        offered_relations: &[Relation::FilesystemLine, Relation::Function],
        rule_count: 2_usize,
        unclaimed_count: 2_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        assert_eq!(session.places.len(), 2_usize);
        let enabled = [
            scan::enabled_rule(
                session.places[0],
                SyntaxGate::AnySyntax,
                RowKeeping::EveryRow,
                0_u32,
            ),
            scan::enabled_rule(
                session.places[1],
                SyntaxGate::AnySyntax,
                RowKeeping::EveryRow,
                0_u32,
            ),
        ];
        let perm = ExecutablePermission::NotExecutable;

        let (unclaimed_res, unclaimed_ans) = session.scan_with_read(
            0_u32,
            FileLanguage::Unclaimed,
            FileRead::Available {
                bytes: FileBytes::from(b"alpha line\nbeta line\n".as_slice()),
                executable: perm,
            },
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: &enabled,
            },
            ProjectNotes::Unwanted,
            Ok(perm),
        );
        unclaimed_res.status.expect("unclaimed scan must succeed");
        assert_eq!(unclaimed_ans.rules.len(), 2_usize);
        assert!(
            matches!(
                &unclaimed_ans.rules[0].answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ),
            "language-filled rule on Unclaimed file must return Empty without MissingInput, got {:?}",
            unclaimed_ans.rules[0].answer
        );
        file::assert_rows(
            &unclaimed_ans.rules[1].answer,
            2_usize,
            "antijoin against unavailable Function on Unclaimed file must keep all 2 lines",
        );

        let (claimed_res, claimed_ans) = session.scan_claimed(
            1_u32,
            b"fn_alpha",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        claimed_res.status.expect("claimed scan must succeed");
        file::assert_rows(
            &claimed_ans.rules[0].answer,
            1_usize,
            "claimed file must still emit Function rows",
        );
        assert!(
            matches!(
                &claimed_ans.rules[1].answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ),
            "antijoin on claimed file with matching Function must be Empty, got {:?}",
            claimed_ans.rules[1].answer
        );
    });
    log.assert_all_balanced();
}

#[test]
fn scan_project_only_rule_never_returns_missing_input() {
    let log = PointLog::default();
    let relations = [plan::catalog_plan_relation(Relation::FilesystemFile)];
    let rule_project =
        plan::project_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &["path"]);
    let programs = plan::build_programs(&relations, &[rule_project], &KIND_NAMES);
    let paths = [
        SourcePath::from("README.md"),
        SourcePath::from("src/lib.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::FilesystemFile],
        offered_relations: &[],
        rule_count: 1_usize,
        unclaimed_count: 1_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled = [scan::enabled_rule(
            session.places[0],
            SyntaxGate::AnySyntax,
            RowKeeping::OnePerKey,
            0_u32,
        )];
        let perm = ExecutablePermission::NotExecutable;

        let (unclaimed_res, unclaimed_ans) = session.scan_with_read(
            0_u32,
            FileLanguage::Unclaimed,
            FileRead::Available {
                bytes: FileBytes::from(b"readme\n".as_slice()),
                executable: perm,
            },
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: &enabled,
            },
            ProjectNotes::Unwanted,
            Ok(perm),
        );
        unclaimed_res
            .status
            .expect("project-only scan on unclaimed file must succeed");
        assert!(
            matches!(
                &unclaimed_ans.rules[0].answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ),
            "RuleCut::ProjectOnly on Unclaimed file must return Empty instead of MissingInput, got {:?}",
            unclaimed_ans.rules[0].answer
        );

        let (claimed_res, claimed_ans) = session.scan_claimed(
            1_u32,
            b"fn_alpha",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        claimed_res
            .status
            .expect("project-only scan on claimed file must succeed");
        assert!(
            matches!(
                &claimed_ans.rules[0].answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ),
            "RuleCut::ProjectOnly on Claimed file must return Empty instead of MissingInput, got {:?}",
            claimed_ans.rules[0].answer
        );
    });
    log.assert_all_balanced();
}

#[derive(Clone, Copy)]
struct HostJoinCase<'a> {
    file_id: FileId,
    path: SourcePath<'a>,
    bytes: &'a [u8],
    expected_rows: usize,
    msg: &'a str,
}

fn assert_host_join_case<'a, S>(
    service: &'a S,
    scratch: &mut S::Scratch<'a>,
    sink: &mut RecordingSink,
    place: BindingPlace,
    case: HostJoinCase<'_>,
) where
    S: ScanServicePort<
            Instruments = Off,
            Host = LargeTextHost,
            Project = DemoProjectTables,
            Store = Store,
        >,
{
    let observe = DemoFileProject(ProjectSearchScope::Undeclared);
    let projects: [DemoProjectTables; 0] = [];
    let root = RootPath::from("/repo".to_owned());
    let enabled = [scan::enabled_rule(
        place,
        SyntaxGate::AcceptedOnly,
        RowKeeping::EveryRow,
        0_u32,
    )];
    let perm = ExecutablePermission::NotExecutable;
    let mut ans = FileAnswers::default();
    let scan_out = file::bind(service, &projects, &observe, sink, scratch).scan(
        file::make_scan_file(
            (case.file_id, case.path),
            FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            FileRead::Available {
                bytes: FileBytes::from(case.bytes),
                executable: perm,
            },
            EnabledRules {
                selection: SelectionNumber::from(0_u32),
                rules: &enabled,
            },
            ProjectNotes::Unwanted,
            Ok(perm),
            &root,
        ),
        &mut ans,
    );
    scan_out.status.expect("host join scan ok");
    if case.expected_rows == 0_usize {
        assert!(
            matches!(&ans.rules[0].answer, RuleAnswer::Empty { partial } if partial.is_empty()),
            "{}, got {:?}",
            case.msg,
            ans.rules[0].answer
        );
    } else {
        file::assert_rows(&ans.rules[0].answer, case.expected_rows, case.msg);
    }
}

#[test]
fn host_table_text_interning_matches_low_and_high_text_ids_with_zero_false_collisions() {
    let (host_shape, host) = scan::build_large_text_host();
    let programs = rule::build_host_join_programs(host_shape, &KIND_NAMES);
    let service = scan::build_host_scan_service();
    let reqs = ScreenRequirements::for_programs(&programs);
    let conn = walk::demo_connection("alpha", Off);
    let linked = plan::linked_language("alpha", &KIND_NAMES, &[Relation::SyntaxTree]);
    let offers = [screen::available_offer(Relation::SyntaxTree)];
    let (kinds, fields) = (screen::demo_kinds(), screen::demo_fields());
    let screen_lang = screen::screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        vocabulary: &graph::vocabulary(&conn, Off),
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [scan::make_hosted_scan_binding(0_usize, 0_u32)];
    let places = [BindingPlace(Count::from(0_usize))];
    let claimed = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let targets = [ScanTarget {
        language: claimed,
        bindings: &places,
    }];
    let paths = [
        SourcePath::from("src/low_id.ext"),
        SourcePath::from("src/high_id.ext"),
        SourcePath::from("src/collision_check.ext"),
    ];
    let hosts = [host];
    let shared = file::prepare(&service, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: &paths,
    });
    let mut scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let mut sink = RecordingSink::default();
    let cases: [(&[u8], usize, &str); 3] = [
        (
            b"host_entry_005",
            1_usize,
            "host text entry with TextId < 300 must match",
        ),
        (
            b"host_entry_310",
            1_usize,
            "host text entry with TextId >= 300 must match",
        ),
        (
            b"blank root function call",
            0_usize,
            "tokens with low group TextIds not in host table must produce ZERO false collisions",
        ),
    ];
    for (idx, (bytes, expected_rows, msg)) in cases.into_iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx).unwrap_or(0_u32));
        assert_host_join_case(
            &service,
            &mut scratch,
            &mut sink,
            places[0],
            HostJoinCase {
                file_id,
                path: paths[idx],
                bytes,
                expected_rows,
                msg,
            },
        );
    }
    scratch.close();
}

#[test]
fn split_rule_absent_crossings_skip_carry_gather_and_pack_zero_rows() {
    let log = PointLog::default();
    let tree_shape = plan::catalog_shape(Relation::SyntaxTree);
    let rule = rule::split_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "target_fn")),
            select_where(0_usize, col_glob_any("text", "call_x")),
            project_cols(1_usize, &["file", "span"]),
        ],
        &[0_usize, 1_usize, 2_usize],
        &[1_usize, 2_usize],
        &tree_shape,
        SplitEmit {
            step: 3_usize,
            subject: "file",
            subject_col: 0_u32,
            key_cols: &[],
        },
    );
    let programs = rule::build_mixed_programs(
        &[plan::catalog_plan_relation(Relation::SyntaxTree)],
        &[rule],
        &KIND_NAMES,
    );
    let paths = [
        SourcePath::from("src/all_absent.ext"),
        SourcePath::from("src/one_absent.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree],
        offered_relations: &[Relation::SyntaxTree],
        rule_count: 1_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled = [scan::enabled_rule(
            session.places[0],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        )];
        let perm = ExecutablePermission::NotExecutable;

        // File 0: neither `target_fn` nor `call_x` exists -> all crossings absent -> 0 carry gathers, 0 carried blocks/rows.
        let (res0, _) = session.scan_claimed(
            0_u32,
            b"other_one other_two",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        res0.status.expect("all-absent split scan ok");
        assert_eq!(
            log.pair("execute.carry.gather").0,
            0_usize,
            "all-absent split rule must invoke execute.carry.gather 0 times"
        );
        assert_eq!(session.sink.carried_blocks, 0_usize);
        assert_eq!(session.sink.carried_rows, 0_usize);

        // File 1: `target_fn` exists, `call_x` absent -> Verdict::Absent -> gathers ONLY crossing 0 (1 gather, NOT 2!).
        let (res1, _) = session.scan_claimed(
            1_u32,
            b"target_fn helper_fn",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        res1.status.expect("partial-absent split scan ok");
        assert_eq!(
            log.pair("execute.carry.gather").0,
            1_usize,
            "Verdict::Absent split rule must skip absent crossing and gather only the 1 present crossing"
        );
        assert_eq!(session.sink.carried_blocks, 1_usize);
        assert_eq!(session.sink.carried_rows, 1_usize);
    });
    log.assert_all_balanced();
}

#[test]
fn split_rule_crossing_bound_filters_carried_rows_strictly_below_unfiltered_table() {
    let log = PointLog::default();
    let rule = rule::build_bounded_split_rule();
    let programs = rule::build_mixed_programs(
        &[plan::catalog_plan_relation(Relation::SyntaxTree)],
        &[rule],
        &KIND_NAMES,
    );
    let paths = [
        SourcePath::from("src/many_nodes.ext"),
        SourcePath::from("src/no_target.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree],
        offered_relations: &[Relation::SyntaxTree],
        rule_count: 1_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled = [scan::enabled_rule(
            session.places[0],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        )];
        let perm = ExecutablePermission::NotExecutable;

        // File 0 has 10 tokens (11 syntax tree rows including root), only 1 matches `target_fn`.
        // Unfiltered crossing 0 would pack 11 rows; bounded crossing 0 must pack ONLY 1 row (+ 1 row for crossing 1 = 2 total).
        let (res0, _) = session.scan_claimed(
            0_u32,
            b"target_fn a1 a2 a3 a4 a5 a6 a7 a8 a9",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        res0.status.expect("bounded split scan ok");
        assert_eq!(
            session.sink.carried_rows, 2_usize,
            "bounded crossing must pack strictly 1 matching node row (2 total across both crossings), not all 11 unfiltered AST rows"
        );

        // File 1 has 10 tokens, 0 match `target_fn` -> projection_domain marks crossing 0 absent too -> 0 carried rows!
        let rows_before = session.sink.carried_rows;
        let gathers_before = log.pair("execute.carry.gather").0;
        let (res1, _) = session.scan_claimed(
            1_u32,
            b"other_0 other_1 other_2 other_3 other_4 other_5 other_6 other_7 other_8 other_9",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        res1.status.expect("empty-demand bounded split scan ok");
        assert_eq!(
            session.sink.carried_rows, rows_before,
            "empty demand domain must pack 0 additional rows"
        );
        assert_eq!(
            log.pair("execute.carry.gather").0,
            gathers_before,
            "empty demand domain with projection_domain=Needed must skip execute.carry.gather completely"
        );
    });
    log.assert_all_balanced();
}

#[test]
fn split_rule_recovered_file_after_absent_file_does_not_drop_crossings_from_stale_scratch() {
    let log = PointLog::default();
    let tree_shape = plan::catalog_shape(Relation::SyntaxTree);
    let rule = rule::split_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "target_fn")),
            select_where(0_usize, col_glob_any("text", "call_x")),
            project_cols(1_usize, &["file", "span"]),
        ],
        &[0_usize, 1_usize, 2_usize],
        &[1_usize, 2_usize],
        &tree_shape,
        SplitEmit {
            step: 3_usize,
            subject: "file",
            subject_col: 0_u32,
            key_cols: &[],
        },
    );
    let programs = rule::build_mixed_programs(
        &[plan::catalog_plan_relation(Relation::SyntaxTree)],
        &[rule],
        &KIND_NAMES,
    );
    let paths = [
        SourcePath::from("src/clean_absent.ext"),
        SourcePath::from("src/syntax_err.ext"),
    ];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree],
        offered_relations: &[Relation::SyntaxTree],
        rule_count: 1_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled = [scan::enabled_rule(
            session.places[0],
            SyntaxGate::AnySyntax,
            RowKeeping::EveryRow,
            0_u32,
        )];
        let perm = ExecutablePermission::NotExecutable;

        // File 0 (clean parse): `target_fn` exists, `call_x` absent -> Verdict::Absent populates
        // `ScreenScratch::absent` with crossing 1 = Absent.
        let (res0, _) = session.scan_claimed(
            0_u32,
            b"target_fn helper_fn",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        res0.status.expect("clean partial-absent split scan ok");
        assert_eq!(session.sink.carried_blocks, 1_usize);
        assert_eq!(session.sink.carried_rows, 1_usize);

        // File 1 (recovered parse on the SAME ScanScratch): `checks` is suppressed so `Verdict::Run`
        // runs; both `target_fn` and `call_x` are present and NEITHER crossing may be dropped by
        // stale `ScreenScratch::absent` left over from File 0.
        let blocks_before = session.sink.carried_blocks;
        let rows_before = session.sink.carried_rows;
        let (res1, _) = session.scan_claimed(
            1_u32,
            b"target_fn call_x",
            perm,
            SelectionNumber::from(0_u32),
            &enabled,
            ProjectNotes::Unwanted,
        );
        res1.status.expect("recovered split scan ok");
        assert_eq!(
            session.sink.carried_blocks - blocks_before,
            2_usize,
            "recovered file must carry BOTH crossings without dropping crossing 1 from stale scratch.absent"
        );
        assert_eq!(
            session.sink.carried_rows - rows_before,
            2_usize,
            "recovered file must carry 1 row per crossing (2 total)"
        );
    });
    log.assert_all_balanced();
}

#[test]
fn host_refused_analysis_rule_never_fills_during_syntax_screening() {
    let log = PointLog::default();
    let host = DemoHost(plan::catalog_shape(Relation::Function));
    let relations = [
        plan::catalog_plan_relation(Relation::SyntaxTree),
        plan::catalog_plan_relation(Relation::Function),
        PlanRelation {
            name: RelationName::from("excluded_functions".to_owned()),
            source: RelationSource::Hosted(HostedNumber::from(0_u32)),
            shape: host.0.clone(),
        },
    ];
    let syntax = plan::local_planned_rule(
        0,
        vec![
            base(0),
            select_where(0, col_glob_any("text", "target_fn")),
            project_cols(1, &["file", "span"]),
        ],
        2,
        "file",
        0,
        &["span"],
    );
    let analysis = plan::local_planned_rule(
        1,
        vec![
            base(1),
            select_where(0, col_glob_any("name", "target_fn")),
            base(2),
            antijoin_on(1, 2, "name"),
            project_cols(3, &["file", "span"]),
        ],
        4,
        "file",
        0,
        &["span"],
    );
    let programs = plan::build_programs(&relations, &[syntax, analysis], &KIND_NAMES);
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree, Relation::Function],
        offered_relations: &[Relation::SyntaxTree, Relation::Function],
        rule_count: 2,
        unclaimed_count: 0,
        paths: &[SourcePath::from("src/mixed.ext")],
    };
    let bindings = [
        file::make_scan_binding(0),
        scan::make_hosted_scan_binding(0, 1),
    ];
    scan::with_scan_bindings(
        &file::scan_service(log.clone()),
        &log,
        &spec,
        &bindings,
        &[host],
        |session| {
            let enabled = [
                scan::enabled_rule(
                    session.places[1],
                    SyntaxGate::AcceptedOnly,
                    RowKeeping::EveryRow,
                    1,
                ),
                scan::enabled_rule(
                    session.places[0],
                    SyntaxGate::AcceptedOnly,
                    RowKeeping::EveryRow,
                    0,
                ),
            ];
            let (result, answers) = session.scan_claimed(
                0,
                b"target_fn",
                ExecutablePermission::NotExecutable,
                SelectionNumber::from(0_u32),
                &enabled,
                ProjectNotes::Unwanted,
            );
            result.status.expect("mixed scan succeeds");
            assert_eq!(log.outcomes("demo.analysis"), ["skipped"]);
            assert_eq!(log.outcomes("demo.function"), Vec::<&str>::new());
            assert_eq!(answers.rules.len(), 2);
            assert!(matches!(
                answers.rules[0].answer,
                RuleAnswer::Refused(FileRefusal::IncompleteFill)
            ));
            file::assert_rows(&answers.rules[1].answer, 1, "syntax rule");
        },
    );
    log.assert_all_balanced();
}

#[test]
fn scan_partial_attribution_is_independent_of_other_enabled_rules() {
    let log = PointLog::default();
    let relations = [
        plan::catalog_plan_relation(Relation::SyntaxTree),
        plan::catalog_plan_relation(Relation::Function),
    ];
    let rule_syntax = plan::local_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "missing_token")),
            project_cols(1_usize, &["file", "span"]),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    let rule_partial_func = plan::local_planned_rule(
        1_u32,
        vec![base(1_u32), project_cols(0_usize, &["file", "span"])],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    let programs = plan::build_programs(&relations, &[rule_syntax, rule_partial_func], &KIND_NAMES);
    let paths = [SourcePath::from("src/partial_fill.ext")];
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree, Relation::Function],
        offered_relations: &[Relation::SyntaxTree, Relation::Function],
        rule_count: 2_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        assert!(session.places.len() > 1_usize);
        let r_syntax = scan::enabled_rule(
            session.places[0],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        );
        let r_func = scan::enabled_rule(
            session.places[1],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            1_u32,
        );
        let perm = ExecutablePermission::NotExecutable;

        let (solo_res, solo_ans) = session.scan_claimed(
            0_u32,
            b"fn_one",
            perm,
            SelectionNumber::from(0_u32),
            &[r_syntax],
            ProjectNotes::Unwanted,
        );
        solo_res.status.expect("solo scan ok");
        assert!(
            matches!(
                &solo_ans.rules[0].answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ),
            "solo syntax rule must be Empty with no partials, got {:?}",
            solo_ans.rules[0].answer
        );

        let (pair_res, pair_ans) = session.scan_claimed(
            0_u32,
            b"fn_one",
            perm,
            SelectionNumber::from(1_u32),
            &[r_func, r_syntax],
            ProjectNotes::Unwanted,
        );
        pair_res.status.expect("paired scan ok");
        assert_eq!(log.outcomes("demo.analysis"), ["skipped", "requested"]);
        assert_eq!(log.outcomes("demo.function"), ["filled"]);
        assert!(
            matches!(
                &pair_ans.rules[0].answer,
                RuleAnswer::Rows { partial, .. } if !partial.is_empty()
            ),
            "Function rule must return rows and record its partial read, got {:?}",
            pair_ans.rules[0].answer
        );
        assert!(
            matches!(
                &pair_ans.rules[1].answer,
                RuleAnswer::Empty { partial } if partial.is_empty()
            ),
            "syntax rule outcome must remain Empty with no partials even when Function rule runs first, got {:?}",
            pair_ans.rules[1].answer
        );
    });
    log.assert_all_balanced();
}

#[test]
fn enabled_node_only_query_never_projects_the_token_suffix() {
    let log = PointLog::default();
    let rules = ["root", "function"]
        .into_iter()
        .enumerate()
        .map(|(index, kind)| {
            plan::local_planned_rule(
                u32::try_from(index).unwrap(),
                vec![
                    base(0),
                    select_where(0, rule::col_eq_text("kind", kind)),
                    project_cols(1, &["file", "span", "id"]),
                ],
                2,
                "file",
                0,
                &["span"],
            )
        })
        .collect::<Vec<_>>();
    let mut relation = plan::catalog_plan_relation(Relation::SyntaxTree);
    relation.shape = relation
        .shape
        .as_ref()
        .iter()
        .filter(|column| column.name.as_ref() != "text")
        .cloned()
        .collect::<Vec<_>>()
        .into();
    let programs = plan::build_programs(&[relation], &rules, &KIND_NAMES);
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::SyntaxTree],
        offered_relations: &[Relation::SyntaxTree],
        rule_count: 2,
        unclaimed_count: 0,
        paths: &[SourcePath::from("one.ext"), SourcePath::from("two.ext")],
    };
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        for (index, rows, total) in [(0_usize, 1, 1), (1, 2, 5)] {
            let enabled = [scan::enabled_rule(
                session.places[index],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0,
            )];
            let number = u32::try_from(index).unwrap();
            let (scan, answers) = session.scan_claimed(
                number,
                b"one call_skip two",
                ExecutablePermission::NotExecutable,
                SelectionNumber::from(number),
                &enabled,
                ProjectNotes::Unwanted,
            );
            scan.status.expect("enabled binding runs");
            file::assert_rows(&answers.rules[0].answer, rows, "selected kind");
            assert_eq!(log.count_sum("language.walk", "elements"), total);
        }
    });
}

fn token_fault(condition: PlanExpression, source: &[u8]) -> FileRefusal {
    let rule = plan::local_planned_rule(
        0,
        vec![
            base(0),
            select_where(0, condition),
            project_cols(1, &["file", "span", "id"]),
        ],
        2,
        "file",
        0,
        &["span"],
    );
    let programs = plan::build_programs(
        &[plan::catalog_plan_relation(Relation::SyntaxTree)],
        &[rule],
        &KIND_NAMES,
    );
    scan_fault(&programs, &[Relation::SyntaxTree], source)
}

/// Compare ordinary demand with the full projection forced by requesting notes.
fn scan_fault(programs: &Programs, relations: &[Relation], source: &[u8]) -> FileRefusal {
    let log = PointLog::default();
    let spec = ScanHarnessSpec {
        programs,
        supplied_relations: relations,
        offered_relations: relations,
        rule_count: 1,
        unclaimed_count: 0,
        paths: &[
            SourcePath::from("ordinary.ext"),
            SourcePath::from("forced.ext"),
        ],
    };
    let mut faults = Vec::new();
    scan::with_scan_worker(&file::scan_service(log.clone()), &log, &spec, |session| {
        let enabled = [scan::enabled_rule(
            session.places[0],
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0,
        )];
        for (index, notes) in [
            (0, ProjectNotes::Unwanted),
            (
                1,
                ProjectNotes::Wanted {
                    manifest: ManifestRole::NotManifest,
                },
            ),
        ] {
            let (scan, answers) = session.scan_claimed(
                index,
                source,
                ExecutablePermission::NotExecutable,
                SelectionNumber::from(index),
                &enabled,
                notes,
            );
            scan.status.expect("file delivered");
            let RuleAnswer::Refused(fault) = &answers.rules[0].answer else {
                panic!(
                    "expected operator refusal, got {:?}",
                    answers.rules[0].answer
                );
            };
            faults.push(fault.clone());
        }
    });
    assert_eq!(faults[0], faults[1]);
    faults.remove(0)
}

#[test]
fn token_fault_from_invalid_literal_precedes_kind_filter() {
    let condition = rule::expr_and(
        rule::col_matches("text", "[invalid"),
        rule::col_eq_text("kind", "root"),
    );
    assert!(
        matches!(token_fault(condition, b"one"), FileRefusal::Unbound(reason) if reason.as_ref().contains("regex [invalid"))
    );
}

#[test]
fn token_fault_from_dynamic_pattern_precedes_kind_filter() {
    assert_dynamic_pattern_fault("root");
}

#[test]
fn token_fault_from_dynamic_pattern_precedes_absent_kind_filter() {
    assert_dynamic_pattern_fault("call");
}

fn assert_dynamic_pattern_fault(kind: &str) {
    let PlanExpression::Call(mut call) = rule::col_matches("text", "x") else {
        panic!("expected matches");
    };
    call.arguments.reverse();
    let condition = rule::expr_and(PlanExpression::Call(call), rule::col_eq_text("kind", kind));
    assert!(matches!(
        token_fault(condition, b"["),
        FileRefusal::Operator(OperatorFault::InvalidPattern(_))
    ));
}

#[test]
fn token_fault_from_text_base_precedes_kind_filter() {
    assert_eq!(
        token_fault(rule::col_eq_text("kind", "root"), b"<invalid-span>"),
        FileRefusal::Operator(OperatorFault::InvalidSpan)
    );
}

#[test]
fn partially_absent_split_still_reports_invalid_token_text() {
    // The child crossing has a row and needs no spelling. Only the screened
    // tree crossing reads the malformed token before filtering its text.
    let relations = [Relation::SyntaxChild, Relation::SyntaxTree];
    let file_shape = plan::catalog_shape(Relation::SyntaxTree)
        .as_ref()
        .iter()
        .filter(|column| column.name.as_ref() == "file")
        .cloned()
        .collect::<Vec<_>>()
        .into();
    let split = rule::split_planned_rule(
        0,
        vec![
            base(0),
            project_cols(0, &["file"]),
            base(1),
            select_where(2, col_glob_any("text", "absent_kw")),
            project_cols(3, &["file"]),
            project_cols(1, &["file"]),
        ],
        &[0, 1, 2, 3, 4],
        &[1, 4],
        &file_shape,
        SplitEmit {
            step: 5,
            subject: "file",
            subject_col: 0,
            key_cols: &[],
        },
    );
    let programs = rule::build_mixed_programs(
        &relations.map(plan::catalog_plan_relation),
        &[split],
        &KIND_NAMES,
    );
    assert_eq!(
        scan_fault(&programs, &relations, b"<invalid-span>"),
        FileRefusal::Operator(OperatorFault::InvalidSpan)
    );
}
