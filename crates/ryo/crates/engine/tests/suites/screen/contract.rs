//! Public contract tests for `ScreenService`: verdicts, exact certification, soundness, tag cache, and points.

use crate::program_builder::{
    base, bind_programs, build_programs, catalog_plan_relation, catalog_shape, col_glob_any,
    linked_language, local_planned_rule, select_where,
};
use crate::recorder::PointLog;
use crate::rule_builder::{
    build_mixed_programs, col_eq_text, col_matches, expr_and, project_cols, split_planned_rule,
};
use crate::screen_fixture::{
    FakeScreenFile, available_offer, build_tree, demo_fields, demo_kinds, project_words,
    screen_language, screen_service,
};
use crate::subject::{
    LocationColumn, Occupancy, ParseRecovery, Presence, Screen as _, ScreenRequirements,
    ScreenScratch, ScreenTarget, Screens, Verdict,
};
use crate::walk_fixture::{FIELD_NAME, KIND_CALL, KIND_FUNC, KIND_ROOT};
use ryo_operators::RuleOrdinal;
use ryo_plan::BindingNumber;
use ryo_programs::Programs;
use ryo_relations::Relation;
use ryo_table::{CellWord, Count, Position};

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn prepare_verdict_screens(log: &PointLog) -> (Programs, Screens) {
    let service = screen_service(log.clone());
    let rule0 = local_planned_rule(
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
    let rule1 = local_planned_rule(
        1_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "target_fn")),
        ],
        1_usize,
        "file",
        0_u32,
        &[],
    );
    let tree_shape = catalog_shape(Relation::SyntaxTree);
    let rule2 = split_planned_rule(
        2_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("text", "target_fn")),
            select_where(0_usize, col_glob_any("text", "call_x")),
            project_cols(1_usize, &["file", "span"]),
        ],
        &[0_usize, 1_usize, 2_usize],
        &[1_usize, 2_usize],
        &tree_shape,
        3_usize,
        "file",
        0_u32,
        &[],
    );
    let programs = build_mixed_programs(
        &[catalog_plan_relation(Relation::SyntaxTree)],
        &[rule0, rule1, rule2],
        &KIND_NAMES,
    );
    let lang = linked_language("alpha", &KIND_NAMES, &[Relation::SyntaxTree]);
    let (bound, mut owner_dict) = bind_programs(
        &programs,
        Some(&lang),
        &KIND_NAMES,
        &[(0, 0), (1, 1), (2, 2)],
    );
    let offers = [available_offer(Relation::SyntaxTree)];
    let (kinds, fields) = (demo_kinds(), demo_fields());
    let screen_lang = screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::default();
    let screens = service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[
            RuleOrdinal::from(0_u32),
            RuleOrdinal::from(1_u32),
            RuleOrdinal::from(2_u32),
        ],
        ScreenTarget::Claimed(&screen_lang),
        &mut owner_dict,
    );
    assert!(usize::from(screens.requirement_programs()) >= 2_usize);
    (programs, screens)
}

fn make_projected_file(
    programs: &Programs,
    path: &str,
    src: &[u8],
    tokens: &[(u16, Option<u16>, u32, u32)],
) -> FakeScreenFile {
    let mut dict =
        ryo_symbols::intern::service::layer(ryo_programs::load::service::symbols(programs));
    let words = project_words(&mut dict, src, tokens);
    FakeScreenFile::new(
        build_tree(KIND_ROOT, u32::try_from(src.len()).unwrap_or(0_u32), tokens),
        src,
        path,
        dict,
        Some(words),
    )
}

fn assert_screen_points(log: &PointLog) {
    log.assert_all_balanced();
    for point in [
        "screen.prepare",
        "screen.prepare.live",
        "screen.prepare.proof",
        "screen.prepare.bind_clauses",
        "screen.contents",
        "screen.clauses",
        "screen.checks",
        "screen.witness.run",
        "screen.checks.witness",
        "screen.checks.exact",
    ] {
        let (enters, leaves) = log.pair(point);
        assert!(
            enters > 0_usize && enters == leaves,
            "expected balanced non-zero enter/leave on `{point}`, got ({enters}, {leaves})"
        );
    }
}

#[test]
fn screen_verdicts_cover_skip_exact_candidate_run_absent_deferred_empty_and_balanced_points() {
    let log = PointLog::default();
    let (programs, screens) = prepare_verdict_screens(&log);
    let service = screen_service(log.clone());
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
        BindingNumber(Count::from(2_usize)),
    ];
    let mut scratch = ScreenScratch::default();

    // File 1: `target_fn` present, `call_x` absent -> ExactCandidate, Run, Absent.
    let file1 = make_projected_file(
        &programs,
        "src/alpha.ext",
        b"target_fn helper_fn",
        &[
            (KIND_FUNC, Some(FIELD_NAME), 0_u32, 9_u32),
            (KIND_FUNC, Some(FIELD_NAME), 10_u32, 19_u32),
        ],
    );
    let mut verdicts = [Verdict::Run; 3];
    service.contents(&screens, &bindings, &file1, &mut scratch, &mut verdicts);
    assert_eq!(verdicts, [Verdict::Run, Verdict::Run, Verdict::Run]);
    service.checks(&screens, &bindings, &file1, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::ExactCandidate, Verdict::Run, Verdict::Absent]
    );
    let located: Vec<_> = scratch.located(&screens, bindings[0]).collect();
    assert_eq!(located.len(), 1_usize);
    assert_eq!(
        located[0].columns,
        &[
            LocationColumn::File,
            LocationColumn::Span,
            LocationColumn::Node
        ]
    );
    assert_eq!(located[0].nodes.occupancy(), Occupancy::Occupied);
    let positions: Vec<Position> = located[0].nodes.iter().collect();
    assert_eq!(positions, vec![Position::from(1_u32)]);
    assert_eq!(
        scratch.absent(bindings[2]),
        &[Presence::Present, Presence::Absent]
    );

    // File 2: empty -> Skip in contents, DeferredEmpty for split rule in checks.
    let file2 = make_projected_file(&programs, "src/empty.ext", b"", &[]);
    let mut verdicts2 = [Verdict::Run; 3];
    service.contents(&screens, &bindings, &file2, &mut scratch, &mut verdicts2);
    assert_eq!(verdicts2, [Verdict::Skip, Verdict::Skip, Verdict::Run]);
    service.checks(&screens, &bindings, &file2, &mut scratch, &mut verdicts2);
    assert_eq!(
        verdicts2,
        [Verdict::Skip, Verdict::Skip, Verdict::DeferredEmpty]
    );
    assert_eq!(
        scratch.absent(bindings[2]),
        &[Presence::Absent, Presence::Absent]
    );

    // File 3: both present -> ExactCandidate, Run, Run.
    let file3 = make_projected_file(
        &programs,
        "src/both.ext",
        b"target_fn call_x",
        &[
            (KIND_FUNC, Some(FIELD_NAME), 0_u32, 9_u32),
            (KIND_CALL, None, 10_u32, 16_u32),
        ],
    );
    let mut verdicts3 = [Verdict::Run; 3];
    service.contents(&screens, &bindings, &file3, &mut scratch, &mut verdicts3);
    service.checks(&screens, &bindings, &file3, &mut scratch, &mut verdicts3);
    assert_eq!(
        verdicts3,
        [Verdict::ExactCandidate, Verdict::Run, Verdict::Run]
    );
    assert_screen_points(&log);
}

#[test]
fn screen_soundness_never_falsely_skips_under_recovered_parse_or_read_in_part() {
    let log = PointLog::default();
    let service = screen_service(log.clone());
    let rule_func = local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "file", 2_u32, &["span"]);
    let programs = build_programs(
        &[catalog_plan_relation(Relation::Function)],
        &[rule_func],
        &KIND_NAMES,
    );
    let lang = linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let (bound, mut owner_dict) = bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [available_offer(Relation::Function)];
    let (kinds, fields) = (demo_kinds(), demo_fields());
    let screen_lang = screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::default();
    let screens = service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Claimed(&screen_lang),
        &mut owner_dict,
    );

    let bindings = [BindingNumber(Count::from(0_usize))];
    let mut scratch = ScreenScratch::default();
    let mut present_file = make_projected_file(&programs, "src/clean.ext", b"", &[]);
    let zero = CellWord::from(0_u64);
    present_file.add_fact_row(Relation::Function, &[zero, zero, zero, zero]);
    let mut present_verdicts = [Verdict::Skip];
    service.contents(
        &screens,
        &bindings,
        &present_file,
        &mut scratch,
        &mut present_verdicts,
    );
    service.checks(
        &screens,
        &bindings,
        &present_file,
        &mut scratch,
        &mut present_verdicts,
    );
    assert_eq!(
        present_verdicts,
        [Verdict::Run],
        "populated Function must run"
    );

    let mut file = make_projected_file(&programs, "src/clean.ext", b"", &[]);
    file.mark_empty(Relation::Function);

    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &bindings, &file, &mut scratch, &mut verdicts);
    service.checks(&screens, &bindings, &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Skip],
        "complete empty Function must skip"
    );

    file.parse = ParseRecovery::Recovered;
    let mut rec_verdicts = [Verdict::Run];
    service.contents(&screens, &bindings, &file, &mut scratch, &mut rec_verdicts);
    service.checks(&screens, &bindings, &file, &mut scratch, &mut rec_verdicts);
    assert_eq!(rec_verdicts, [Verdict::Run]);
    assert_eq!(scratch.distinct_pairs(), Count::from(0_usize));

    file.parse = ParseRecovery::Whole;
    file.partial.push(Relation::Function);
    let mut partial_verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &bindings,
        &file,
        &mut scratch,
        &mut partial_verdicts,
    );
    service.checks(
        &screens,
        &bindings,
        &file,
        &mut scratch,
        &mut partial_verdicts,
    );
    assert_eq!(partial_verdicts, [Verdict::Run]);
    log.assert_all_balanced();
}

#[test]
fn screen_scratch_tag_slot_cache_reuses_entries_without_stale_cross_file_leakage() {
    let log = PointLog::default();
    let service = screen_service(log.clone());
    let rule_pat = local_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            select_where(
                0_usize,
                expr_and(
                    col_eq_text("kind", "function"),
                    col_matches("text", "^hit_[0-9]+$"),
                ),
            ),
        ],
        1_usize,
        "file",
        0_u32,
        &[],
    );
    let programs = build_programs(
        &[catalog_plan_relation(Relation::SyntaxTree)],
        &[rule_pat],
        &KIND_NAMES,
    );
    let lang = linked_language("alpha", &KIND_NAMES, &[Relation::SyntaxTree]);
    let (bound, mut owner_dict) = bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [available_offer(Relation::SyntaxTree)];
    let (kinds, fields) = (demo_kinds(), demo_fields());
    let screen_lang = screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::default();
    let screens = service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Claimed(&screen_lang),
        &mut owner_dict,
    );

    let bindings = [BindingNumber(Count::from(0_usize))];
    let mut scratch = ScreenScratch::default();
    let mut shared_dict =
        ryo_symbols::intern::service::layer(ryo_programs::load::service::symbols(&programs));
    let hit_tokens = [(KIND_FUNC, Some(FIELD_NAME), 0_u32, 5_u32)];
    let miss_tokens = [(KIND_FUNC, Some(FIELD_NAME), 0_u32, 6_u32)];
    let hit_words = project_words(&mut shared_dict, b"hit_7", &hit_tokens);
    let miss_words = project_words(&mut shared_dict, b"miss_7", &miss_tokens);
    let frozen = ryo_symbols::intern::service::freeze(shared_dict);

    let mk = |path: &str, src: &[u8], toks: &[(u16, Option<u16>, u32, u32)], words: Vec<_>| {
        FakeScreenFile::new(
            build_tree(KIND_ROOT, u32::try_from(src.len()).unwrap_or(0_u32), toks),
            src,
            path,
            ryo_symbols::intern::service::layer(&frozen),
            Some(words),
        )
    };

    let file_a = mk("src/a.ext", b"hit_7", &hit_tokens, hit_words.clone());
    let mut ver_a = [Verdict::Run];
    service.contents(&screens, &bindings, &file_a, &mut scratch, &mut ver_a);
    service.checks(&screens, &bindings, &file_a, &mut scratch, &mut ver_a);
    assert_eq!(ver_a, [Verdict::Run]);
    assert!(file_a.text_probes.get() >= 1_usize);

    let file_b = mk("src/b.ext", b"miss_7", &miss_tokens, miss_words);
    let mut ver_b = [Verdict::Run];
    service.contents(&screens, &bindings, &file_b, &mut scratch, &mut ver_b);
    service.checks(&screens, &bindings, &file_b, &mut scratch, &mut ver_b);
    assert_eq!(ver_b, [Verdict::Skip]);

    let file_c = mk("src/c.ext", b"hit_7", &hit_tokens, hit_words);
    let mut ver_c = [Verdict::Run];
    service.contents(&screens, &bindings, &file_c, &mut scratch, &mut ver_c);
    service.checks(&screens, &bindings, &file_c, &mut scratch, &mut ver_c);
    assert_eq!(ver_c, [Verdict::Run]);
    assert_eq!(file_c.text_probes.get(), 0_usize);
    log.assert_all_balanced();
}
