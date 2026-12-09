//! Parity tests proving screen-on matches screen-off evaluation across all soundness invariants.

use super::eval::{ParityFile, eval_spans_screen_off, eval_spans_screen_on};
use super::fixtures::{
    ParityEnv, build_and_bind, col, col_eq, col_fn, local_rule, new_screen_service,
    prepare_claimed_screens, sel,
};
use crate::screen::concepts::clauses::types::{
    BindingClausePlan, ClauseTable, CutStatus, EarlyRetireEligibility, UnsatisfiableFlag,
};
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::interface::Screen as _;
use crate::screen::service::ScreenService;
use crate::screen::types::{
    ParseRecovery, ProjectionCoverage, ScreenRequirements, ScreenScratch, ScreenTarget, Screens,
    ScreensState, Verdict,
};
use rustc_hash::FxHashMap;
use ryo_operators::{
    AntijoinArguments, ExpressionColumn, ExpressionPair, Function, FunctionCall, OperatorCall,
    PlanExpression, ProjectArguments, RelationInput, RowCondition, RuleOrdinal, SelectItem,
    SelectedColumns, SourceAlias, StepNumber,
};
use ryo_plan::BindingNumber;
use ryo_programs::{BoundPrograms, Programs};
use ryo_table::{CellWord, Count};
use ryo_tree::Presence;

fn derived_lower_rule() -> ryo_plan::PlannedRule {
    local_rule(
        2,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::Items(
                    vec![
                        SelectItem {
                            value: PlanExpression::Column(ExpressionColumn {
                                column: col("file"),
                                alias: SourceAlias::Unwritten,
                            }),
                            name: col("file"),
                        },
                        SelectItem {
                            value: PlanExpression::Column(ExpressionColumn {
                                column: col("span"),
                                alias: SourceAlias::Unwritten,
                            }),
                            name: col("span"),
                        },
                        SelectItem {
                            value: PlanExpression::Call(FunctionCall {
                                function: Function::Lower,
                                arguments: vec![PlanExpression::Column(ExpressionColumn {
                                    column: col("text"),
                                    alias: SourceAlias::Unwritten,
                                })],
                            }),
                            name: col("ltext"),
                        },
                    ]
                    .into(),
                ),
                RowCondition::Every,
            ),
            sel(
                1,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::GlobAny, "ltext", "foo").into()),
            ),
        ],
        2,
    )
}

fn build_parity_suite() -> (
    ScreenService<ParityEnv>,
    Programs,
    BoundPrograms,
    Screens,
    Vec<CellWord>,
) {
    // Rule 0 (B1): Antijoin where "excluded_kw" appears ONLY on subtracted right side.
    let r_antijoin = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::GlobAny, "text", "excluded_kw").into()),
            ),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(0),
                right: StepNumber::from(1),
                left_on: vec![col("id")],
                right_on: vec![col("id")],
            }),
            OperatorCall::Project(ProjectArguments {
                from: StepNumber::from(2),
                columns: vec![col("file"), col("span")],
            }),
        ],
        3,
    );
    // Rule 1 (B2): StartsWith("get") must match "getUser".
    let r_starts_with = local_rule(
        1,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::StartsWith, "text", "get").into()),
            ),
        ],
        1,
    );
    // Rule 2 (B3): Derived lower(text) glob_any "foo" must match "FOO".
    let r_derived_lower = derived_lower_rule();
    // Rule 3 (B4): Select with unrepresented condition `kind = "function" AND glob_any(text, "target_fn")`.
    let r_unrepresented = local_rule(
        3,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::All,
                RowCondition::Tested(
                    PlanExpression::And(ExpressionPair {
                        left: Box::new(col_eq("kind", "function")),
                        right: Box::new(col_fn(Function::GlobAny, "text", "target_fn")),
                    })
                    .into(),
                ),
            ),
            OperatorCall::Project(ProjectArguments {
                from: StepNumber::from(1),
                columns: vec![col("file"), col("span"), col("id")],
            }),
        ],
        2,
    );
    let (programs, bound, mut owner_dict, kind_words) = build_and_bind(vec![
        r_antijoin,
        r_starts_with,
        r_derived_lower,
        r_unrepresented,
    ]);
    let service = new_screen_service();
    let screens = prepare_claimed_screens(
        &service,
        &programs,
        &bound,
        &[
            RuleOrdinal::from(0_u32),
            RuleOrdinal::from(1_u32),
            RuleOrdinal::from(2_u32),
            RuleOrdinal::from(3_u32),
        ],
        &mut owner_dict,
    );
    (service, programs, bound, screens, kind_words)
}

#[test]
fn the_screen_never_changes_a_finding() {
    let (service, programs, bound, screens, kind_words) = build_parity_suite();
    let file_normal = ParityFile::new(
        &programs,
        b"getUser FOO target_fn",
        &[(2_u16, 0, 7), (2_u16, 8, 11), (3_u16, 12, 21)],
    );
    let mut file_partial =
        ParityFile::new(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_partial.complete.words = ProjectionCoverage::Partial;
    file_partial.complete.kinds = ProjectionCoverage::Partial;
    let mut file_unknown =
        ParityFile::new(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_unknown.unknown_facts = true;
    let mut file_recovered =
        ParityFile::new(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_recovered.parse = ParseRecovery::Recovered;

    for file in [&file_normal, &file_partial, &file_unknown, &file_recovered] {
        for idx in 0_usize..4_usize {
            let binding = BindingNumber(Count::from(idx));
            let expected = eval_spans_screen_off(&programs, &bound, binding, file, &kind_words);
            let (verdict, actual) = eval_spans_screen_on(
                &service,
                &screens,
                &programs,
                &bound,
                binding,
                file,
                &kind_words,
            );
            assert_eq!(
                actual, expected,
                "screen-on ({verdict:?}) must equal screen-off for binding {idx}"
            );
        }
    }
    let (v3, spans3) = eval_spans_screen_on(
        &service,
        &screens,
        &programs,
        &bound,
        BindingNumber(Count::from(3_usize)),
        &file_normal,
        &kind_words,
    );
    assert_eq!(
        v3,
        Verdict::Run,
        "unrepresented Compare condition must never produce ExactCandidate"
    );
    assert!(
        spans3.is_empty(),
        "call node with target_fn text must produce 0 findings"
    );
}

#[test]
fn answered_rows_equal_evaluated_rows() {
    let (service, programs, bound, screens, kind_words) = build_parity_suite();
    let files = [
        ParityFile::new(&programs, b"keep_fn", &[(2_u16, 0, 7)]),
        ParityFile::new(&programs, b"getUser", &[(2_u16, 0, 7)]),
        ParityFile::new(&programs, b"FOO", &[(2_u16, 0, 3)]),
        ParityFile::new(&programs, b"target_fn", &[(2_u16, 0, 9)]),
        ParityFile::new(&programs, b"target_fn", &[(3_u16, 0, 9)]),
    ];
    for file in &files {
        for idx in 0_usize..4_usize {
            let binding = BindingNumber(Count::from(idx));
            let evaluated = eval_spans_screen_off(&programs, &bound, binding, file, &kind_words);
            let (_, answered) = eval_spans_screen_on(
                &service,
                &screens,
                &programs,
                &bound,
                binding,
                file,
                &kind_words,
            );
            assert_eq!(
                answered, evaluated,
                "answered rows must equal evaluated rows for binding {idx}"
            );
        }
    }
}

#[test]
fn two_screen_service_instances_assign_distinct_process_global_scope_tags() {
    let (_svc, programs, bound, _, _) = build_parity_suite();
    let (svc_a, svc_b) = (new_screen_service(), new_screen_service());
    let mut dict_a = ryo_symbols::intern::service::layer(ryo_programs::symbols(&programs));
    let mut dict_b = ryo_symbols::intern::service::layer(ryo_programs::symbols(&programs));
    let reqs = ScreenRequirements::default();
    let s_a = svc_a.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Unclaimed,
        &mut dict_a,
    );
    let s_b = svc_b.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Unclaimed,
        &mut dict_b,
    );
    assert_ne!(
        s_a.as_ref().program.as_ref().scope_tag,
        s_b.as_ref().program.as_ref().scope_tag,
        "two ScreenService instances must never collide on pattern-cache scope tags"
    );
}

#[test]
fn recovered_parse_with_declared_or_hosted_reads_never_commits_skip() {
    let (_svc, programs, _, _, _) = build_parity_suite();
    let service = new_screen_service();
    let binding = BindingNumber(Count::from(7_usize));
    let mut clauses = ClauseTable::default();
    let _old = clauses.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
            shape_clauses: Box::new([]),
            word_clauses: Box::new([]),
            early_retire: EarlyRetireEligibility::Deferred,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Present,
        },
    );
    let screens = Screens::from(ScreensState {
        program: WitnessProgram::empty(),
        clauses,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    });
    let mut file = ParityFile::new(&programs, b"demo", &[(2_u16, 0, 4)]);
    file.parse = ParseRecovery::Recovered;
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(verdicts, [Verdict::DeferredEmpty]);
}
