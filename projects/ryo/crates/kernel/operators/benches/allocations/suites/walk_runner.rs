//! Heap allocation benchmark for `walk_runner` pre-parse file screening.

use crate::composition::{self, FixtureProvider};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::schema::FileContext;
use ryo_operators::walk_runner;
use ryo_operators::walk_runner::interface::WalkRunnerServicePort as _;
use std::error::Error;
use std::hint;

/// Measure steady-state pre-parse file screening for zero heap allocations.
fn measure_walk_runner() -> Result<(), Box<dyn Error>> {
    let source =
        include_str!("../../../tests/fixtures/walk_runner/screen_and_walk/input.txt").trim();
    let (grammar, plans) = composition::build_sample_pack(source);
    let caps = FixtureProvider::for_source(source.as_bytes()).capabilities();
    let program = compiler::factory::new(Off).compile_with_capabilities(&grammar, caps, &plans)?;
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        decision_dag::factory::new(Off),
        eval,
        Off,
    );
    let mut scratch = runner.new_scratch();

    // Warm internal screening bitsets once.
    assert_eq!(
        runner.screen_file(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        ),
        Flag::Raised,
        "warm screen must admit sample"
    );

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let admitted = hint::black_box(runner.screen_file(
            &mut scratch,
            hint::black_box(&program),
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        ));
        assert_eq!(admitted, Flag::Raised, "measured screen must admit sample");
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let total_bytes = after.total_bytes.saturating_sub(before.total_bytes);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "walk_runner must retain zero live bytes"
    );
    assert_eq!(
        total_blocks, 0_u64,
        "steady-state file screening allocated {total_blocks} blocks"
    );
    ryo_replay::emit_allocation_sample(
        "walk_runner/screen_file",
        max_bytes,
        total_blocks,
        total_bytes,
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn steady_state_walk_runner_screen_allocates_zero_blocks() {
        measure_walk_runner();
    }
}
