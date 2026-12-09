//! Public contract tests for `ScanService`: local answers, exact fast path, syntax gate, host tables, faults, carry, and partials.

use crate::program_builder::{
    base, build_programs, catalog_plan_relation, catalog_shape, col_glob_any, local_planned_rule,
    select_where,
};
use crate::recorder::PointLog;
use crate::rule_builder::{build_mixed_programs, project_cols, split_planned_rule};
use crate::scan_builder::assert_rows;
use crate::scan_harness::{ScanHarnessSpec, enabled_rule, with_scan_worker};
use crate::subject::{
    EnabledRule, ExecutablePermission, FileLanguage, FileRead, FileRefusal, InputReadFailure,
    ManifestRole, ProjectNotes, ProviderFault, RowKeeping, RuleAnswer, RuleCount, Selection,
    SelectionNumber, SyntaxGate,
};
use ryo_language::SourcePath;
use ryo_operators::OperatorFault;
use ryo_relations::Relation;
use ryo_table::{RowCount, StoredRead as _, Tables};

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn assert_provider_fault<S>(answer: &RuleAnswer<S>, expected: ProviderFault)
where
    S: Tables,
    S::Packed: core::fmt::Debug,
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
    ] {
        let (enters, leaves) = log.pair(point);
        assert!(
            enters > 0_usize && enters == leaves,
            "expected balanced non-zero enter/leave on `{point}`, got ({enters}, {leaves})"
        );
    }
}

fn build_local_programs() -> ryo_programs::Programs {
    let rule_exact = local_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "target_fn")),
            project_cols(1_usize, &["file", "span", "id"]),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    let rule_func = local_planned_rule(1_u32, vec![base(1_u32)], 0_usize, "file", 2_u32, &["span"]);
    build_programs(
        &[
            catalog_plan_relation(Relation::SyntaxTree),
            catalog_plan_relation(Relation::Function),
        ],
        &[rule_exact, rule_func],
        &KIND_NAMES,
    )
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
        rule_count: 2_usize,
        unclaimed_count: 0_usize,
        paths: &paths,
    };
    with_scan_worker(&log, &spec, |session| {
        assert_eq!(session.places.len(), 2_usize);
        let places = [session.places[0], session.places[1]];
        let enabled_alpha = [
            enabled_rule(
                places[0],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
            enabled_rule(
                places[1],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
        ];
        let (res_alpha, answers_alpha) = session.scan_claimed(
            0_u32,
            b"target_fn helper_fn",
            ExecutablePermission::NotExecutable,
            Selection::Common(SelectionNumber::from(0_u32)),
            &enabled_alpha,
            ProjectNotes::Unwanted,
        );
        res_alpha.status.expect("alpha scan ok");
        assert_eq!(res_alpha.counters.certified, RuleCount::from(1_u64));
        assert_rows(&answers_alpha.rules[0].answer, 1_usize, "certified rule 0");
        assert_rows(&answers_alpha.rules[1].answer, 2_usize, "function rule 1");

        let enabled_dup = [
            enabled_rule(
                places[1],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            ),
            enabled_rule(
                places[1],
                SyntaxGate::AcceptedOnly,
                RowKeeping::OnePerKey,
                1_u32,
            ),
        ];
        let (res_dup, answers_dup) = session.scan_claimed(
            1_u32,
            b"dup_fn",
            ExecutablePermission::NotExecutable,
            Selection::Individual,
            &enabled_dup,
            ProjectNotes::Unwanted,
        );
        res_dup.status.expect("dup scan ok");
        assert_rows(&answers_dup.rules[0].answer, 2_usize, "EveryRow keeps both");
        assert_rows(
            &answers_dup.rules[1].answer,
            1_usize,
            "OnePerKey deduplicates",
        );
    });
    assert_scan_points(&log);
}

#[test]
fn scan_syntax_gate_partial_read_and_provider_faults() {
    let log = PointLog::default();
    let rule_func = local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "file", 2_u32, &["span"]);
    let programs = build_programs(
        &[catalog_plan_relation(Relation::Function)],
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
    with_scan_worker(&log, &spec, |session| {
        let place = session.places[0];
        let gate_rules = [
            enabled_rule(place, SyntaxGate::AcceptedOnly, RowKeeping::EveryRow, 0_u32),
            enabled_rule(place, SyntaxGate::AnySyntax, RowKeeping::EveryRow, 1_u32),
        ];
        let (gate_res, gate_ans) = session.scan_claimed(
            0_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            Selection::Individual,
            &gate_rules,
            ProjectNotes::Unwanted,
        );
        gate_res.status.expect("syntax err scan ok");
        assert!(matches!(
            gate_ans.rules[0].answer,
            RuleAnswer::SyntaxRejected
        ));
        assert_rows(&gate_ans.rules[1].answer, 1_usize, "AnySyntax runs");

        let one_rule = [enabled_rule(
            place,
            SyntaxGate::AcceptedOnly,
            RowKeeping::EveryRow,
            0_u32,
        )];
        let (partial_res, partial_ans) = session.scan_claimed(
            1_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            Selection::Individual,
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
            Selection::Individual,
            &one_rule,
            ProjectNotes::Unwanted,
        );
        span_res.status.expect("fault span scan ok");
        assert_provider_fault(&span_ans.rules[0].answer, ProviderFault::SpanOutsideFile);

        let (file_res, file_ans) = session.scan_claimed(
            3_u32,
            b"fn_one",
            ExecutablePermission::NotExecutable,
            Selection::Individual,
            &one_rule,
            ProjectNotes::Unwanted,
        );
        file_res.status.expect("fault file scan ok");
        assert_provider_fault(&file_ans.rules[0].answer, ProviderFault::FileNotVisited);
    });
    log.assert_all_balanced();
}

fn build_host_and_carry_programs() -> ryo_programs::Programs {
    let relations = [
        catalog_plan_relation(Relation::FilesystemFile),
        catalog_plan_relation(Relation::FilesystemExecutable),
        catalog_plan_relation(Relation::FilesystemReadFailure),
        catalog_plan_relation(Relation::FilesystemLineCount),
        catalog_plan_relation(Relation::Function),
    ];
    let fn_shape = catalog_shape(Relation::Function);
    let rules = [
        local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]),
        local_planned_rule(1_u32, vec![base(1_u32)], 0_usize, "path", 0_u32, &[]),
        local_planned_rule(2_u32, vec![base(2_u32)], 0_usize, "path", 0_u32, &[]),
        local_planned_rule(3_u32, vec![base(3_u32)], 0_usize, "path", 0_u32, &[]),
        split_planned_rule(
            4_u32,
            vec![base(4_u32), project_cols(0_usize, &["file", "name"])],
            &[0_usize],
            &[0_usize],
            &fn_shape,
            1_usize,
            "file",
            0_u32,
            &[],
        ),
    ];
    build_mixed_programs(&relations, &rules, &KIND_NAMES)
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
    with_scan_worker(&log, &spec, |session| {
        let enabled_all: [EnabledRule; 5] = core::array::from_fn(|idx| {
            enabled_rule(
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
            Selection::Individual,
            &enabled_all,
            ProjectNotes::Wanted {
                manifest: ManifestRole::Manifest,
            },
        );
        avail_res.status.expect("available host + carry scan ok");
        for idx in [0_usize, 1_usize, 3_usize] {
            assert_rows(&avail.rules[idx].answer, 1_usize, "available host rule");
        }
        assert!(matches!(avail.rules[2].answer, RuleAnswer::Empty { .. }));
        assert!(session.sink.carried_blocks >= 1_usize && session.sink.frontiers >= 1_usize);
        assert_eq!(
            (session.sink.notes, session.sink.manifests),
            (1_usize, 1_usize)
        );

        let missing_err = InputReadFailure::from("not found".to_owned());
        let (miss_res, missing) = session.scan_with_read(
            1_u32,
            FileLanguage::Unclaimed,
            FileRead::Missing(&missing_err),
            Selection::Individual,
            &enabled_all[0..4],
            ProjectNotes::Unwanted,
            Err(&missing_err),
        );
        miss_res.status.expect("missing file scan ok");
        assert_rows(&missing.rules[2].answer, 1_usize, "read-failure on Missing");
        for idx in [0_usize, 1_usize, 3_usize] {
            let RuleAnswer::Empty { partial } = &missing.rules[idx].answer else {
                panic!("missing host rule {idx} expected Empty with partial");
            };
            assert_ne!(partial.as_slice(), []);
        }
    });
    log.assert_all_balanced();
}
