//! The hot path must reuse its compiled regular expression and interpreter program.
use instrumentation::recording::Recorder;
use ryo_operators::{
    CompareService, CompareServicePort as _, FunctionItems, PredicateOutcome,
    compare::service::holds,
};
use std::hint::black_box;

#[test]
fn compiled_and_interpreted_alternatives_reuse_the_worker_program() {
    if !crate::isolated(concat!(
        module_path!(),
        "::compiled_and_interpreted_alternatives_reuse_the_worker_program"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();
    let kit = Recorder::default();
    let compare = CompareService::new(FunctionItems::all(), kit.clone());
    let program = compare
        .bind_globs(&["src/*.rs".to_owned().into(), "case[1-3]".to_owned().into()])
        .expect("valid alternatives");
    let snapshot = kit.snapshot().expect("mixed program bound");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::compare::concepts::glob_matching::service::compile_globs"].outcomes
            ["Mixed"],
        1
    );
    assert_eq!(
        points["ryo_operators::compare::concepts::glob_pattern::service::prepare_pattern"].calls,
        1
    );
    let workload = || {
        [b"src/file.rs".as_slice(), b"case3", b"case4"]
            .map(|path| holds(black_box(&program), black_box(path).into()))
    };
    let expected = [
        PredicateOutcome::Holds,
        PredicateOutcome::Holds,
        PredicateOutcome::Fails,
    ];
    assert_eq!(workload(), expected);
    let before = dhat::HeapStats::get();
    for _ in 0_usize..128 {
        assert_eq!(workload(), expected);
    }
    let after = dhat::HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

#[test]
fn borrowing_a_worker_and_matching_symbol_cells_allocates_nothing() {
    use ryo_operators::{
        match_binding::interface::MatchBindingServicePort as _,
        scalar_match::interface::ScalarMatchServicePort as _,
    };
    use ryo_symbols::intern::interface::InternServicePort as _;
    use ryo_table::table::types::CellKind;
    if !crate::isolated(concat!(
        module_path!(),
        "::borrowing_a_worker_and_matching_symbol_cells_allocates_nothing"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();
    let kit = Recorder::default();
    let compare = CompareService::new(FunctionItems::all(), kit.clone());
    let predicate = compare
        .bind(
            ryo_operators::Function::StartsWith,
            b"data/".as_slice().into(),
        )
        .expect("prefix");
    let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
    let mut dictionary =
        dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let cells = [b"data/input".as_slice(), b"other/input"].map(|path| {
        let id = dictionaries.intern(&mut dictionary, path.into());
        u64::from(u32::from(id)).into()
    });
    let mut file = crate::builder::Context {
        dictionaries,
        dictionary,
        rendered: std::collections::BTreeMap::new(),
        bytes: Vec::new(),
    };
    let before = dhat::HeapStats::get();
    {
        let matcher = compare.matcher(&mut file);
        for _ in 0_usize..128 {
            assert_eq!(
                cells.map(|word| matcher.matched(CellKind::Symbol, black_box(word), &predicate)),
                [PredicateOutcome::Holds, PredicateOutcome::Fails]
            );
        }
    }
    let after = dhat::HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    let snapshot = kit.snapshot().expect("no open worker spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::compare::collections::functions::starts_with::item::bind"].calls,
        1
    );
    // Only a replay selecting this leaf opts into per-cell spans. The ordinary
    // recorder still sees the outer binding without allocating for each match.
    assert!(
        !points
            .contains_key("ryo_operators::compare::concepts::scalar_evaluation::service::matched")
    );
}
