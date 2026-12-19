//! DHAT heap allocation suite proving a screened relation is read in place with zero per-cell allocation growth across N=64 and 4N=256 rows.
use crate::program_factory::{base, col_glob_any, select_where};
use crate::screen_fixture::FakeScreenFile;
use crate::subject::screen::interface::{
    ScreenPreparationServicePort as _, ScreenSessionServicePort as _,
};
use crate::subject::screen::types::{
    LocatedNodesIter, NodeSet, ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use crate::walk_fixture::{FIELD_NAME, KIND_FUNC, KIND_ROOT};
use crate::workers;
use crate::{program_factory, screen_fixture};
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellWord, ColumnName, Count};
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Base fact-table row count `N` compared against `4N` rows.
const BASE_ROWS: usize = 64;
/// Four-times fact-table row count `4N`.
const QUAD_ROWS: usize = BASE_ROWS * 4;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn project_cols(step: usize, columns: &[&str]) -> OperatorCall {
    OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(step),
        columns: columns
            .iter()
            .map(|name| ColumnName::from((*name).to_owned()))
            .collect(),
    })
}

fn build_alloc_screens() -> (Programs, Screens) {
    let service = screen_fixture::screen_service(Off);
    // Rule 0 (Option A): pure Project over Function certifies ExactCandidate by reading all N key cells.
    let rule_exact = program_factory::local_planned_rule(
        0_u32,
        vec![base(0_u32), project_cols(0_usize, &["file", "span", "id"])],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    // Rule 1 (Option A): filtering Select over Function.name scans all N symbol cells and returns Run.
    let rule_select = program_factory::local_planned_rule(
        1_u32,
        vec![
            base(0_u32),
            select_where(0_usize, col_glob_any("name", "fn_000")),
        ],
        1_usize,
        "file",
        0_u32,
        &[],
    );
    let programs = program_factory::build_programs(
        &[program_factory::catalog_plan_relation(Relation::Function)],
        &[rule_exact, rule_select],
        &KIND_NAMES,
    );
    let lang = program_factory::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let (bound, mut owner_dict) =
        program_factory::bind_programs(&programs, Some(&lang), &KIND_NAMES, &[(0, 0), (1, 1)]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = screen_fixture::preparation(&service, &screen_fixture::DEMO_IDENTIFIERS)
        .prepare_screens(
            &programs,
            &reqs,
            &bound,
            &[RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)],
            ScreenTarget::Claimed(&screen_lang),
            &mut owner_dict,
        );
    (programs, screens)
}

fn build_fact_file(
    programs: &Programs,
    path: &str,
    row_count: usize,
) -> FakeScreenFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort> {
    let dict_service = workers::dictionaries(Off);
    let mut dict = dict_service.layer(ProgramSymbolsView::from(programs).0);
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
        let sym = u64::from(u32::from(
            dict_service.intern(&mut dict, TextBytes::from(label.as_bytes())),
        ));
        let pos = u64::try_from(idx + 1_usize).expect("pos fits u64");
        let span = (u64::from(start) << 32_u32) | u64::from(end);
        rows.push(vec![
            CellWord::from(pos),
            CellWord::from(sym),
            CellWord::from(0_u64),
            CellWord::from(span),
        ]);
    }
    let words = screen_fixture::project_words(&mut dict, &src, &tokens);
    let mut file = FakeScreenFile::new(
        workers::dictionaries(Off),
        screen_fixture::build_tree(
            KIND_ROOT,
            u32::try_from(src.len()).expect("len fits u32"),
            &tokens,
        ),
        &src,
        path,
        dict,
        Some(words),
    );
    file.set_fact_rows(Relation::Function, &rows);
    file
}

#[test]
fn a_screened_relation_is_read_in_place() {
    if !crate::isolated(concat!(
        module_path!(),
        "::a_screened_relation_is_read_in_place"
    )) {
        return;
    }
    let _profiler = crate::profile("screen/in-place");

    let service = screen_fixture::screen_service(Off);
    let (programs, screens) = build_alloc_screens();
    let small_file = build_fact_file(&programs, "src/rows_n.ext", BASE_ROWS);
    let large_file = build_fact_file(&programs, "src/rows_4n.ext", QUAD_ROWS);
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
    ];
    let mut scratch = ScreenScratch::default();

    // Warm up scratch capacity on the 4N file so bitmasks and slot caches reach steady state.
    let mut warm_verdicts = [Verdict::Run; 2];
    {
        let mut pass = screen_fixture::session(&service, &large_file, &mut scratch);
        pass.contents(&screens, &bindings, &mut warm_verdicts);
        pass.checks(&screens, &bindings, &mut warm_verdicts);
    }
    assert_eq!(warm_verdicts, [Verdict::ExactCandidate, Verdict::Run]);
    let warm_live = crate::live_bytes();

    let mut measure = |file: &FakeScreenFile<_, _>, expected_rows: usize| -> (u64, usize) {
        let mut verdicts = [Verdict::Run; 2];
        let before = crate::blocks();
        {
            let mut pass = screen_fixture::session(&service, file, &mut scratch);
            pass.contents(&screens, &bindings, &mut verdicts);
            pass.checks(&screens, &bindings, &mut verdicts);
        }
        let used = crate::blocks() - before;
        let after_live = crate::live_bytes();
        assert_eq!(verdicts, [Verdict::ExactCandidate, Verdict::Run]);
        let located: Vec<_> = LocatedNodesIter::from((&scratch, &screens, bindings[0])).collect();
        assert_eq!(located.len(), 1_usize);
        assert_eq!(NodeSet::from(located[0]).into_iter().count(), expected_rows);
        (used, after_live)
    };

    let (base_blocks, base_live) = measure(&small_file, BASE_ROWS);
    let (quad_blocks, quad_live) = measure(&large_file, QUAD_ROWS);
    let delta = quad_blocks.saturating_sub(base_blocks);
    assert!(
        base_blocks < u64::try_from(BASE_ROWS / 2_usize).expect("threshold fits u64")
            && delta <= 2_u64,
        "screening {BASE_ROWS} vs {QUAD_ROWS} fact rows must stay O(1) without per-cell allocation growth: base={base_blocks}, quad={quad_blocks}, delta={delta}"
    );
    assert!(
        base_live <= warm_live && quad_live == warm_live,
        "warm screening must not accumulate retained heap across {BASE_ROWS} and {QUAD_ROWS} rows: warm={warm_live} base={base_live} quad={quad_live}"
    );
}
