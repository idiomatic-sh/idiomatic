//! DHAT heap allocation suite proving steady-state `ScreenService::{contents, checks}` allocates 0 heap blocks across N=8 and 4N=32 files.

use crate::program_builder::{
    base, bind_programs, build_programs, catalog_plan_relation, col_glob_any, linked_language,
    local_planned_rule, select_where,
};
use crate::screen_fixture::{
    FakeScreenFile, available_offer, build_tree, demo_fields, demo_kinds, project_words,
    screen_language, screen_service,
};
use crate::subject::{
    Screen as _, ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use crate::walk_fixture::{FIELD_NAME, KIND_FUNC, KIND_ROOT};
use crate::{blocks, isolated};
use instrumentation::Off;
use ryo_operators::RuleOrdinal;
use ryo_plan::BindingNumber;
use ryo_programs::Programs;
use ryo_relations::Relation;
use ryo_table::{CellWord, Count};

/// Base file count `N` compared against `4N` files.
const BASE_FILES: usize = 8;
/// Four-times file count `4N`.
const QUAD_FILES: usize = BASE_FILES * 4;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn build_alloc_screens() -> (Programs, Screens) {
    let service = screen_service(Off);
    let rule_file = local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]);
    let rule_exec = local_planned_rule(1_u32, vec![base(1_u32)], 0_usize, "path", 0_u32, &[]);
    let rule_word = local_planned_rule(
        2_u32,
        vec![
            base(2_u32),
            select_where(0_usize, col_glob_any("text", "missing_kw")),
        ],
        1_usize,
        "file",
        0_u32,
        &[],
    );
    let programs = build_programs(
        &[
            catalog_plan_relation(Relation::FilesystemFile),
            catalog_plan_relation(Relation::FilesystemExecutable),
            catalog_plan_relation(Relation::SyntaxTree),
        ],
        &[rule_file, rule_exec, rule_word],
        &KIND_NAMES,
    );
    let lang = linked_language(
        "alpha",
        &KIND_NAMES,
        &[
            Relation::FilesystemFile,
            Relation::FilesystemExecutable,
            Relation::SyntaxTree,
        ],
    );
    let (bound, mut owner_dict) = bind_programs(
        &programs,
        Some(&lang),
        &KIND_NAMES,
        &[(0, 0), (1, 1), (2, 2)],
    );
    let offers = [
        available_offer(Relation::FilesystemFile),
        available_offer(Relation::FilesystemExecutable),
        available_offer(Relation::SyntaxTree),
    ];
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
    (programs, screens)
}

fn build_alloc_files(programs: &Programs) -> (FakeScreenFile, FakeScreenFile) {
    let mut shared_dict =
        ryo_symbols::intern::service::layer(ryo_programs::load::service::symbols(programs));
    let hit_tokens = [(KIND_FUNC, Some(FIELD_NAME), 0_u32, 9_u32)];
    let miss_tokens = [(KIND_FUNC, Some(FIELD_NAME), 0_u32, 8_u32)];
    let miss_words = project_words(&mut shared_dict, b"other_fn", &miss_tokens);
    let frozen = ryo_symbols::intern::service::freeze(shared_dict);

    let mut file_hit = FakeScreenFile::new(
        build_tree(KIND_ROOT, 9_u32, &hit_tokens),
        b"target_fn",
        "src/hit.ext",
        ryo_symbols::intern::service::layer(&frozen),
        None,
    );
    file_hit.add_fact_row(Relation::FilesystemFile, &[CellWord::from(0_u64)]);
    file_hit.add_fact_row(
        Relation::FilesystemExecutable,
        &[CellWord::from(0_u64), CellWord::from(1_u64)],
    );
    let mut file_miss = FakeScreenFile::new(
        build_tree(KIND_ROOT, 8_u32, &miss_tokens),
        b"other_fn",
        "src/miss.ext",
        ryo_symbols::intern::service::layer(&frozen),
        Some(miss_words),
    );
    file_miss.mark_empty(Relation::FilesystemFile);
    file_miss.mark_empty(Relation::FilesystemExecutable);
    (file_hit, file_miss)
}

#[test]
fn screen_contents_and_checks_allocate_zero_blocks_in_steady_state() {
    if !isolated(concat!(
        module_path!(),
        "::screen_contents_and_checks_allocate_zero_blocks_in_steady_state"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let service = screen_service(Off);
    let (programs, screens) = build_alloc_screens();
    let (file_hit, file_miss) = build_alloc_files(&programs);
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
        BindingNumber(Count::from(2_usize)),
    ];
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run; 3];

    service.contents(
        &screens,
        &bindings[0..2],
        &file_hit,
        &mut scratch,
        &mut verdicts[0..2],
    );
    service.checks(
        &screens,
        &bindings[0..2],
        &file_hit,
        &mut scratch,
        &mut verdicts[0..2],
    );
    verdicts = [Verdict::Run; 3];
    service.contents(&screens, &bindings, &file_miss, &mut scratch, &mut verdicts);
    service.checks(&screens, &bindings, &file_miss, &mut scratch, &mut verdicts);

    let mut run_batch = |count: usize| -> u64 {
        let before = blocks();
        for idx in 0..count {
            verdicts = [Verdict::Run; 3];
            if idx % 2_usize == 0_usize {
                service.contents(
                    &screens,
                    &bindings[0..2],
                    &file_hit,
                    &mut scratch,
                    &mut verdicts[0..2],
                );
                service.checks(
                    &screens,
                    &bindings[0..2],
                    &file_hit,
                    &mut scratch,
                    &mut verdicts[0..2],
                );
                assert_eq!(&verdicts[0..2], &[Verdict::Run, Verdict::Run]);
            } else {
                service.contents(&screens, &bindings, &file_miss, &mut scratch, &mut verdicts);
                service.checks(&screens, &bindings, &file_miss, &mut scratch, &mut verdicts);
                assert_eq!(verdicts, [Verdict::Skip, Verdict::Skip, Verdict::Skip]);
            }
        }
        blocks() - before
    };

    let base_blocks = run_batch(BASE_FILES);
    let quad_blocks = run_batch(QUAD_FILES);
    assert_eq!(
        (base_blocks, quad_blocks),
        (0_u64, 0_u64),
        "steady-state ScreenService::contents + checks must allocate 0 heap blocks across N={BASE_FILES} and 4N={QUAD_FILES} files"
    );
}
