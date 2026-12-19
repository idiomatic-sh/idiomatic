//! Public contract tests for `ScreenService`: verdicts, exact certification, soundness, tag cache, and points.
use crate::program_factory::{base, col_glob_any, select_where};
use crate::recorder::PointLog;
use crate::rule_factory::{
    SplitEmit, col_eq_text, col_matches, col_ne_text, expr_and, project_cols,
};
use crate::screen_fixture::FakeScreenFile;
use crate::store_recorder::Crossings;
use crate::subject::screen::concepts::exact::types::LocationColumn;
use crate::subject::screen::interface::{
    ScreenFileServicePort, ScreenPreparationServicePort as _, ScreenServicePort,
    ScreenSessionServicePort as _,
};
use crate::subject::screen::types::{
    LocatedNodesIter, NodeSet, Occupancy, ParseRecovery, ScreenPlan, ScreenRequirements,
    ScreenResults, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use crate::walk_fixture::{FIELD_NAME, KIND_CALL, KIND_FUNC, KIND_ROOT};
use crate::workers;
use crate::{program_factory, rule_factory, screen_fixture};
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::types::{CellWord, Count, Offset, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::tree_read::types::{FieldCode, KindBits};
use ryo_tree::trees::interface::TreesServicePort as _;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn prepare_verdict_screens(log: &PointLog) -> (Programs, Screens) {
    let service = screen_fixture::screen_service(log.clone());
    // Rule 0 (B4 Option A): pure identity-preserving Project over exact-eligible Function certifies ExactCandidate.
    let rule0 = program_factory::local_planned_rule(
        0_u32,
        vec![base(1_u32), project_cols(0_usize, &["file", "span", "id"])],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    // Rule 1: filtering Select with residual `text != "keep_out"` + Project returns Run (never ExactCandidate),
    // while still skipping empty files in contents via the `target_fn` text witness.
    let rule1 = program_factory::local_planned_rule(
        1_u32,
        vec![
            base(0_u32),
            select_where(
                0_usize,
                expr_and(
                    col_glob_any("text", "target_fn"),
                    col_ne_text("text", "keep_out"),
                ),
            ),
            project_cols(1_usize, &["file", "span", "id"]),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    let tree_shape = program_factory::catalog_shape(Relation::SyntaxTree);
    let rule2 = rule_factory::split_planned_rule(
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
        SplitEmit {
            step: 3_usize,
            subject: "file",
            subject_col: 0_u32,
            key_cols: &[],
        },
    );
    let programs = rule_factory::build_mixed_programs(
        &[
            program_factory::catalog_plan_relation(Relation::SyntaxTree),
            program_factory::catalog_plan_relation(Relation::Function),
        ],
        &[rule0, rule1, rule2],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language(
        "alpha",
        &KIND_NAMES,
        &[Relation::SyntaxTree, Relation::Function],
    );
    let (bound, mut owner_dict) = program_factory::bind_programs(
        &programs,
        Some(&lang),
        &KIND_NAMES,
        &[(0, 0), (1, 1), (2, 2)],
    );
    let offers = [
        screen_fixture::available_offer(Relation::SyntaxTree),
        screen_fixture::available_offer(Relation::Function),
    ];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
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
    assert!(usize::from(ScreenPlan::from(&screens).requirement_programs) >= 2_usize);
    (programs, screens)
}

fn make_projected_file(
    programs: &Programs,
    path: &str,
    src: &[u8],
    tokens: &[(u16, Option<u16>, u32, u32)],
) -> FakeScreenFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort> {
    let mut dict = workers::dictionaries(Off).layer(ProgramSymbolsView::from(programs).0);
    let words = screen_fixture::project_words(&mut dict, src, tokens);
    FakeScreenFile::new(
        workers::dictionaries(Off),
        screen_fixture::build_tree(KIND_ROOT, u32::try_from(src.len()).unwrap_or(0_u32), tokens),
        src,
        path,
        dict,
        Some(words),
    )
}

fn assert_screen_points(log: &PointLog) {
    log.assert_all_balanced();
    for point in [
        "screen.prepare_screens",
        "screen.prepare.live",
        "screen.prepare.roots",
        "screen.prepare.proof",
        "screen.prepare.arrange",
        "screen.prepare.bind_clauses",
        "screen.prepare.bind_atoms",
        "screen.prepare.rows_and_skips",
        "screen.screen.contents",
        "screen.screen.checks",
        "screen.checks.row_guards",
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
    let service = screen_fixture::screen_service(log.clone());
    let bindings = [0_usize, 1, 2].map(|index| BindingNumber(Count::from(index)));
    let mut scratch = ScreenScratch::default();

    // File 1: `Function` populated + `target_fn` present, `call_x` absent -> ExactCandidate, Run, Absent.
    let mut file1 = make_projected_file(
        &programs,
        "src/alpha.ext",
        b"target_fn helper_fn",
        &[
            (KIND_FUNC, Some(FIELD_NAME), 0_u32, 9_u32),
            (KIND_FUNC, Some(FIELD_NAME), 10_u32, 19_u32),
        ],
    );
    file1.set_fact_rows(
        Relation::Function,
        &[vec![
            CellWord::from(1_u64),
            CellWord::from(0_u64),
            CellWord::from(0_u64),
            CellWord::from(9_u64),
        ]],
    );
    let verdicts = run_verdict_file(
        &service,
        &file1,
        &mut scratch,
        &screens,
        &bindings,
        [Verdict::Run, Verdict::Run, Verdict::Run],
    );
    assert_eq!(
        verdicts,
        [Verdict::ExactCandidate, Verdict::Run, Verdict::Absent]
    );
    assert_first_file_locations(&scratch, &screens, &bindings);

    // File 2: empty -> filled rule0 stays Run until checks, syntax rule1 skips in contents, split rule2 defers to DeferredEmpty.
    let mut file2 = make_projected_file(&programs, "src/empty.ext", b"", &[]);
    file2.set_fact_rows::<&[CellWord]>(Relation::Function, &[]);
    let verdicts2 = run_verdict_file(
        &service,
        &file2,
        &mut scratch,
        &screens,
        &bindings,
        [Verdict::Run, Verdict::Skip, Verdict::Run],
    );
    assert_eq!(
        verdicts2,
        [Verdict::Skip, Verdict::Skip, Verdict::DeferredEmpty]
    );
    assert_eq!(&scratch[bindings[2]], &[Presence::Absent, Presence::Absent]);

    // File 3: both present + Function populated -> ExactCandidate, Run, Run.
    let mut file3 = make_projected_file(
        &programs,
        "src/both.ext",
        b"target_fn call_x",
        &[
            (KIND_FUNC, Some(FIELD_NAME), 0_u32, 9_u32),
            (KIND_CALL, None, 10_u32, 16_u32),
        ],
    );
    file3.set_fact_rows(
        Relation::Function,
        &[vec![
            CellWord::from(1_u64),
            CellWord::from(0_u64),
            CellWord::from(0_u64),
            CellWord::from(9_u64),
        ]],
    );
    let verdicts3 = run_verdict_file(
        &service,
        &file3,
        &mut scratch,
        &screens,
        &bindings,
        [Verdict::Run; 3],
    );
    assert_eq!(
        verdicts3,
        [Verdict::ExactCandidate, Verdict::Run, Verdict::Run]
    );
    assert_screen_points(&log);
}

fn run_verdict_file<S, F>(
    service: &S,
    file: &F,
    scratch: &mut ScreenScratch,
    screens: &Screens,
    bindings: &[BindingNumber; 3],
    expected_contents: [Verdict; 3],
) -> [Verdict; 3]
where
    S: ScreenServicePort,
    F: ScreenFileServicePort,
{
    let mut mut_verdicts = [Verdict::Run; 3];
    let mut pass = screen_fixture::session(service, file, scratch);
    pass.contents(screens, bindings, &mut mut_verdicts);
    assert_eq!(mut_verdicts, expected_contents);
    pass.checks(screens, bindings, &mut mut_verdicts);
    mut_verdicts
}

fn assert_first_file_locations(
    scratch: &ScreenScratch,
    screens: &Screens,
    bindings: &[BindingNumber; 3],
) {
    let located: Vec<_> = LocatedNodesIter::from((scratch, screens, bindings[0])).collect();
    assert_eq!(located.len(), 1_usize);
    let first_cols: &[LocationColumn] = located[0].into();
    let first_nodes = NodeSet::from(located[0]);
    assert_eq!(
        first_cols,
        &[
            LocationColumn::File,
            LocationColumn::Span,
            LocationColumn::Node
        ]
    );
    assert_eq!(Occupancy::from(&first_nodes), Occupancy::Occupied);
    assert_eq!(
        first_nodes.into_iter().collect::<Vec<Position>>(),
        vec![Position::from(1_u32)]
    );
    assert_eq!(
        LocatedNodesIter::from((scratch, screens, bindings[1])).count(),
        0_usize,
        "B4 Option A: filtering Select rule must not produce exact located nodes"
    );
    assert_eq!(
        &scratch[bindings[2]],
        &[Presence::Present, Presence::Absent]
    );
}

#[test]
fn screen_soundness_never_falsely_skips_under_recovered_parse_or_read_in_part() {
    let log = PointLog::default();
    let service = screen_fixture::screen_service(log.clone());
    let rule_func = program_factory::local_planned_rule(
        0_u32,
        vec![base(0_u32)],
        0_usize,
        "file",
        2_u32,
        &["span"],
    );
    let programs = program_factory::build_programs(
        &[program_factory::catalog_plan_relation(Relation::Function)],
        &[rule_func],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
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
    present_file.set_fact_rows(Relation::Function, &[vec![zero, zero, zero, zero]]);
    let mut present_verdicts = [Verdict::Skip];
    {
        let mut pass = screen_fixture::session(&service, &present_file, &mut scratch);
        pass.contents(&screens, &bindings, &mut present_verdicts);
        pass.checks(&screens, &bindings, &mut present_verdicts);
    }
    assert_eq!(
        present_verdicts,
        [Verdict::Run],
        "populated Function must run"
    );

    let mut file = make_projected_file(&programs, "src/clean.ext", b"", &[]);
    file.set_fact_rows::<&[CellWord]>(Relation::Function, &[]);

    let mut verdicts = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(&service, &file, &mut scratch);
        pass.contents(&screens, &bindings, &mut verdicts);
        pass.checks(&screens, &bindings, &mut verdicts);
    }
    assert_eq!(
        verdicts,
        [Verdict::Skip],
        "complete empty Function must skip"
    );

    file.parse = ParseRecovery::Recovered;
    let mut rec_verdicts = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(&service, &file, &mut scratch);
        pass.contents(&screens, &bindings, &mut rec_verdicts);
        pass.checks(&screens, &bindings, &mut rec_verdicts);
    }
    assert_eq!(rec_verdicts, [Verdict::Run]);
    assert_eq!(
        ScreenResults::from(&scratch).distinct_pairs,
        Count::from(0_usize)
    );

    file.parse = ParseRecovery::Whole;
    file.partial.push(Relation::Function);
    let mut partial_verdicts = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(&service, &file, &mut scratch);
        pass.contents(&screens, &bindings, &mut partial_verdicts);
        pass.checks(&screens, &bindings, &mut partial_verdicts);
    }
    assert_eq!(partial_verdicts, [Verdict::Run]);
    log.assert_all_balanced();
}

#[test]
fn screen_scratch_tag_slot_cache_reuses_entries_without_stale_cross_file_leakage() {
    let log = PointLog::default();
    let service = screen_fixture::screen_service(log.clone());
    let rule_pat = program_factory::local_planned_rule(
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
    let programs = program_factory::build_programs(
        &[program_factory::catalog_plan_relation(Relation::SyntaxTree)],
        &[rule_pat],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language("alpha", &KIND_NAMES, &[Relation::SyntaxTree]);
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [screen_fixture::available_offer(Relation::SyntaxTree)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
            &programs,
            &reqs,
            &bound,
            &[RuleOrdinal::from(0_u32)],
            ScreenTarget::Claimed(&screen_lang),
            &mut owner_dict,
        );

    let bindings = [BindingNumber(Count::from(0_usize))];
    let mut scratch = ScreenScratch::default();
    let shared_dict_service = workers::dictionaries(Off);
    let mut shared_dict = shared_dict_service.layer(ProgramSymbolsView::from(&programs).0);
    let hit_tokens = [(KIND_FUNC, Some(FIELD_NAME), 0_u32, 5_u32)];
    let miss_tokens = [(KIND_FUNC, Some(FIELD_NAME), 0_u32, 6_u32)];
    let hit_words = screen_fixture::project_words(&mut shared_dict, b"hit_7", &hit_tokens);
    let miss_words = screen_fixture::project_words(&mut shared_dict, b"miss_7", &miss_tokens);
    let frozen = shared_dict_service.freeze(shared_dict);

    let mk = |path: &str, src: &[u8], toks: &[(u16, Option<u16>, u32, u32)], words: Vec<_>| {
        FakeScreenFile::new(
            workers::dictionaries(Off),
            screen_fixture::build_tree(KIND_ROOT, u32::try_from(src.len()).unwrap_or(0_u32), toks),
            src,
            path,
            workers::dictionaries(Off).layer(&frozen),
            Some(words),
        )
    };

    let file_a = mk("src/a.ext", b"hit_7", &hit_tokens, hit_words.clone());
    let mut ver_a = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(&service, &file_a, &mut scratch);
        pass.contents(&screens, &bindings, &mut ver_a);
        pass.checks(&screens, &bindings, &mut ver_a);
    }
    assert_eq!(ver_a, [Verdict::ExactCandidate]);
    assert!(file_a.text_probes.get() >= 1_usize);

    let file_b = mk("src/b.ext", b"miss_7", &miss_tokens, miss_words);
    let mut ver_b = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(&service, &file_b, &mut scratch);
        pass.contents(&screens, &bindings, &mut ver_b);
        pass.checks(&screens, &bindings, &mut ver_b);
    }
    assert_eq!(ver_b, [Verdict::Skip]);

    let file_c = mk("src/c.ext", b"hit_7", &hit_tokens, hit_words);
    let mut ver_c = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(&service, &file_c, &mut scratch);
        pass.contents(&screens, &bindings, &mut ver_c);
        pass.checks(&screens, &bindings, &mut ver_c);
    }
    assert_eq!(ver_c, [Verdict::ExactCandidate]);
    assert_eq!(file_c.text_probes.get(), 0_usize);
    log.assert_all_balanced();
}

#[test]
fn screen_crossings_equal_the_cells_read() {
    let service = screen_fixture::screen_service(Off);
    let rule_exact = program_factory::local_planned_rule(
        0_u32,
        vec![base(0_u32), project_cols(0_usize, &["file", "span", "id"])],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    let programs = program_factory::build_programs(
        &[program_factory::catalog_plan_relation(Relation::Function)],
        &[rule_exact],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
            &programs,
            &reqs,
            &bound,
            &[RuleOrdinal::from(0_u32)],
            ScreenTarget::Claimed(&screen_lang),
            &mut owner_dict,
        );
    let bindings = [BindingNumber(Count::from(0_usize))];
    let mut scratch = ScreenScratch::default();

    for row_count in [32_usize, 128_usize] {
        let crossings = Crossings::default();
        let mut src = Vec::new();
        let mut tokens = Vec::with_capacity(row_count);
        let mut rows = Vec::with_capacity(row_count);
        for idx in 0_usize..row_count {
            if idx > 0_usize {
                src.push(b' ');
            }
            let start = u32::try_from(src.len()).expect("start fits u32");
            let label = format!("fn_{idx:03}");
            src.extend_from_slice(label.as_bytes());
            let end = u32::try_from(src.len()).expect("end fits u32");
            tokens.push((KIND_FUNC, Some(FIELD_NAME), start, end));
            let pos = u64::try_from(idx + 1_usize).expect("pos fits u64");
            let span = (u64::from(start) << 32_u32) | u64::from(end);
            rows.push(vec![
                CellWord::from(pos),
                CellWord::from(0_u64),
                CellWord::from(0_u64),
                CellWord::from(span),
            ]);
        }
        let mut dict = workers::dictionaries(Off).layer(ProgramSymbolsView::from(&programs).0);
        let words = screen_fixture::project_words(&mut dict, &src, &tokens);
        let mut file = FakeScreenFile::with_counter(
            workers::dictionaries(Off),
            screen_fixture::build_tree(
                KIND_ROOT,
                u32::try_from(src.len()).expect("len fits u32"),
                &tokens,
            ),
            &src,
            "src/crossings.ext",
            dict,
            Some(words),
            crossings.clone(),
        );
        file.set_fact_rows(Relation::Function, &rows);
        crossings.reset();

        let mut verdicts = [Verdict::Run];
        {
            let mut pass = screen_fixture::session(&service, &file, &mut scratch);
            pass.contents(&screens, &bindings, &mut verdicts);
            pass.checks(&screens, &bindings, &mut verdicts);
        }
        assert_eq!(verdicts, [Verdict::ExactCandidate]);
        let located: Vec<_> = LocatedNodesIter::from((&scratch, &screens, bindings[0])).collect();
        assert_eq!(located.len(), 1_usize);
        assert_eq!(NodeSet::from(located[0]).into_iter().count(), row_count);

        let snap = crossings.snapshot();
        assert_eq!(
            (snap.owned_cell, snap.fact_cell, snap.owned_at, snap.fact_at),
            (0_usize, 0_usize, 0_usize, row_count),
            "ScreenService must read filled facts via column cursors only (1 cell/row)"
        );
    }
}

#[test]
fn screen_unclaimed_skips_language_filled_relation_and_runs_engine_relation() {
    let log = PointLog::default();
    let service = screen_fixture::screen_service(log.clone());
    let rule_func = program_factory::local_planned_rule(
        0_u32,
        vec![base(0_u32)],
        0_usize,
        "file",
        2_u32,
        &["span"],
    );
    let rule_lines = program_factory::local_planned_rule(
        1_u32,
        vec![base(1_u32)],
        0_usize,
        "file",
        0_u32,
        &["span"],
    );
    let programs = program_factory::build_programs(
        &[
            program_factory::catalog_plan_relation(Relation::Function),
            program_factory::catalog_plan_relation(Relation::FilesystemLine),
        ],
        &[rule_func, rule_lines],
        &KIND_NAMES,
    );
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, None, &KIND_NAMES, &[(0, 0), (1, 1)]);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
            &programs,
            &reqs,
            &bound,
            &[RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)],
            ScreenTarget::Unclaimed,
            &mut owner_dict,
        );
    assert!(
        ScreenPlan::from(&screens).asked_first.is_empty(),
        "unclaimed screen target must never schedule provider-filled relations in asked_first"
    );

    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
    ];
    let mut scratch = ScreenScratch::default();

    // Unclaimed file with unknown engine facts: Function skips, FilesystemLine runs.
    let unknown_file = make_projected_file(&programs, "README.md", b"hello\nworld\n", &[]);
    let mut unknown_verdicts = [Verdict::Run; 2];
    {
        let mut pass = screen_fixture::session(&service, &unknown_file, &mut scratch);
        pass.contents(&screens, &bindings, &mut unknown_verdicts);
        pass.checks(&screens, &bindings, &mut unknown_verdicts);
    }
    assert_eq!(
        unknown_verdicts,
        [Verdict::Skip, Verdict::Run],
        "unclaimed target must skip language-filled Function and run engine FilesystemLine"
    );

    // Unclaimed file with populated engine rows: Function still skips, FilesystemLine runs.
    let mut populated_file = make_projected_file(&programs, "README.md", b"hello\nworld\n", &[]);
    let zero = CellWord::from(0_u64);
    populated_file.set_fact_rows(Relation::FilesystemLine, &[vec![zero, zero, zero, zero]]);
    let mut populated_verdicts = [Verdict::Run; 2];
    {
        let mut pass = screen_fixture::session(&service, &populated_file, &mut scratch);
        pass.contents(&screens, &bindings, &mut populated_verdicts);
        pass.checks(&screens, &bindings, &mut populated_verdicts);
    }
    assert_eq!(
        populated_verdicts,
        [Verdict::Skip, Verdict::Run],
        "populated engine relation must run while language-filled Function skips on unclaimed files"
    );
    log.assert_all_balanced();
}

fn build_parent_child_tree(
    parent_kind: u16,
    child_kind: u16,
    child_field: u16,
) -> impl TreeReadServicePort {
    let mut tree = crate::fake_store::trees(Off).empty();
    let writer = tree.writer(Count::from(8_usize));
    writer.enter_node(
        KindBits::from(parent_kind),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.enter_node(
        KindBits::from(child_kind),
        FieldCode::from(child_field),
        Offset::from(2_u32),
    );
    writer.leave_node(Offset::from(6_u32));
    writer.leave_node(Offset::from(8_u32));
    let _done = writer.finished();
    tree
}

fn check_single_binding<S>(
    service: &S,
    screens: &Screens,
    binding: BindingNumber,
    file: &FakeScreenFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort>,
    scratch: &mut ScreenScratch,
) -> Verdict
where
    S: ScreenServicePort,
{
    let mut verdicts = [Verdict::Run];
    {
        let mut pass = screen_fixture::session(service, file, scratch);
        pass.contents(screens, &[binding], &mut verdicts);
        pass.checks(screens, &[binding], &mut verdicts);
    }
    verdicts[0]
}

#[test]
fn child_field_filter_after_parent_edge_join_never_intersects_child_field_with_parent_kind() {
    let log = PointLog::default();
    let service = screen_fixture::screen_service(log.clone());
    let rule = rule_factory::build_parent_edge_child_field_rule();
    let programs = rule_factory::build_mixed_programs(
        &[
            program_factory::catalog_plan_relation(Relation::SyntaxTree),
            program_factory::catalog_plan_relation(Relation::SyntaxChild),
        ],
        &[rule],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language(
        "alpha",
        &KIND_NAMES,
        &[Relation::SyntaxTree, Relation::SyntaxChild],
    );
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [
        screen_fixture::available_offer(Relation::SyntaxTree),
        screen_fixture::available_offer(Relation::SyntaxChild),
    ];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
            &programs,
            &reqs,
            &bound,
            &[RuleOrdinal::from(0_u32)],
            ScreenTarget::Claimed(&screen_lang),
            &mut owner_dict,
        );
    let frozen_owner = workers::dictionaries(Off).freeze(owner_dict);
    let binding = BindingNumber(Count::from(0_usize));
    let mut scratch = ScreenScratch::default();

    let matching_file = FakeScreenFile::new(
        workers::dictionaries(Off),
        build_parent_child_tree(KIND_FUNC, KIND_CALL, FIELD_NAME),
        b"fn call()",
        "src/match.ext",
        workers::dictionaries(Off).layer(&frozen_owner),
        None,
    );
    assert_eq!(
        check_single_binding(&service, &screens, binding, &matching_file, &mut scratch),
        Verdict::Run,
        "function parent with name-field call child MUST return Verdict::Run, NEVER Skip"
    );

    let non_matching_file = FakeScreenFile::new(
        workers::dictionaries(Off),
        build_parent_child_tree(KIND_FUNC, KIND_CALL, 0_u16),
        b"fn other",
        "src/skip.ext",
        workers::dictionaries(Off).layer(&frozen_owner),
        None,
    );
    assert_eq!(
        check_single_binding(
            &service,
            &screens,
            binding,
            &non_matching_file,
            &mut scratch
        ),
        Verdict::Skip,
        "function parent without any name-field child must still be soundly skipped"
    );
    log.assert_all_balanced();
}

#[test]
fn split_crossing_bound_key_on_reordered_fact_projection_filters_raw_catalog_column() {
    let log = PointLog::default();
    let service = screen_fixture::screen_service(log.clone());
    let rule = rule_factory::build_reordered_fact_keyed_split_rule();
    let programs = rule_factory::build_mixed_programs(
        &[program_factory::catalog_plan_relation(Relation::Function)],
        &[rule],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0)]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
            &programs,
            &reqs,
            &bound,
            &[RuleOrdinal::from(0_u32)],
            ScreenTarget::Claimed(&screen_lang),
            &mut owner_dict,
        );
    let TextLookup::Found(target_word) =
        workers::dictionaries(Off).find(&owner_dict, TextBytes::from(b"target_fn".as_slice()))
    else {
        panic!("bind_programs must have interned crossing key `target_fn` into owner_dict");
    };
    let other_word =
        workers::dictionaries(Off).intern(&mut owner_dict, TextBytes::from(b"other_fn".as_slice()));
    let frozen_owner = workers::dictionaries(Off).freeze(owner_dict);
    let binding = BindingNumber(Count::from(0_usize));
    let mut scratch = ScreenScratch::default();

    // Matching file: raw Function row [id=0, name=target_word, file=0, span=0].
    let mut matching_file = FakeScreenFile::new(
        workers::dictionaries(Off),
        screen_fixture::build_tree(KIND_ROOT, 9_u32, &[(KIND_FUNC, None, 0, 9)]),
        b"target_fn",
        "src/match.ext",
        workers::dictionaries(Off).layer(&frozen_owner),
        None,
    );
    matching_file.set_fact_rows(
        Relation::Function,
        &[[
            CellWord::from(0_u64),
            CellWord::from(u64::from(u32::from(target_word))),
            CellWord::from(0_u64),
            CellWord::from(0_u64),
        ]],
    );
    assert_eq!(
        check_single_binding(&service, &screens, binding, &matching_file, &mut scratch),
        Verdict::Run,
        "reordered split crossing BoundKey must check raw catalog col 1 (`name`), never falsely pruning a matching file"
    );

    // Non-matching file: raw col 1 (`name`) = other_word, while raw col 2 (`file`) holds target_word.
    let mut non_matching_file = FakeScreenFile::new(
        workers::dictionaries(Off),
        screen_fixture::build_tree(KIND_ROOT, 8_u32, &[(KIND_FUNC, None, 0, 8)]),
        b"other_fn",
        "src/miss.ext",
        workers::dictionaries(Off).layer(&frozen_owner),
        None,
    );
    non_matching_file.set_fact_rows(
        Relation::Function,
        &[[
            CellWord::from(0_u64),
            CellWord::from(u64::from(u32::from(other_word))),
            CellWord::from(u64::from(u32::from(target_word))),
            CellWord::from(0_u64),
        ]],
    );
    assert_eq!(
        check_single_binding(
            &service,
            &screens,
            binding,
            &non_matching_file,
            &mut scratch
        ),
        Verdict::DeferredEmpty,
        "non-matching raw catalog col 1 (`name`) must soundly prune even when raw col 2 equals target_word"
    );
    log.assert_all_balanced();
}
