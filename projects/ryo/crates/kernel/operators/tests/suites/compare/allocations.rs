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
