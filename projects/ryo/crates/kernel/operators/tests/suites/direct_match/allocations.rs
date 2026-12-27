//! Bounded heap allocation proof for `direct_match` execution and CFG reachability.

use crate::composition::{self, FixtureProvider, PublishPolicy};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::Count;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use ryo_operators::direct_match::concepts::{
    compiler, evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort as _;
use ryo_operators::direct_match::schema::FileContext;
use ryo_operators::walk_runner;
use std::hint;

/// Measure steady-state execution of a compiled pack on a pre-warmed `DirectMatchService`.
fn measure_direct_match() {
    let source = include_str!("../../fixtures/direct_match/projection/input.txt").trim();
    let (grammar, plans) = composition::build_sample_pack(source);
    let provider = FixtureProvider::for_source(source.as_bytes());
    let program = compiler::factory::new(Off)
        .compile_with_capabilities(&grammar, provider.capabilities(), &plans)
        .expect("sample pack compiles");
    let policy = PublishPolicy;
    let sc_eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        trie_dispatch::factory::new(Off),
        eval,
        Off,
    );
    let mut exec = ryo_operators::factory::new(&provider, runner, Off);
    let (flow, query, owner) = composition::build_sample_flow();
    let reach = flow_reachability::factory::new(Off);

    // Warm reusable internal scratch buffers once before measuring steady-state per-file execution.
    let warm_hits = exec
        .execute(
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        )
        .expect("warm execute");
    assert_eq!(warm_hits.len(), 2);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
            )
            .expect("measured execute"),
        );
        assert_eq!(hits.len(), 2);
        let spans = hint::black_box(
            reach
                .paths(&flow, Count(0), &query, owner)
                .expect("flow paths"),
        );
        assert_eq!(spans.len(), 1);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn steady_state_direct_match_fits_allocation_budget() {
        measure_direct_match();
    }
}
