//! External contract tests for `direct_match` compilation, execution, and CFG reachability.

use crate::composition::{self, FixtureProvider};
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
use ryo_operators::direct_match::schema::{FileContext, ScreenMode};
use ryo_operators::walk_runner;

#[test]
fn direct_match_executes_node_and_token_clauses_end_to_end() {
    let source = include_str!("../../fixtures/direct_match/projection/input.txt").trim();
    let expected: usize = include_str!("../../fixtures/direct_match/projection/expected.txt")
        .trim()
        .parse()
        .expect("numeric hit count");
    let (grammar, plans) = composition::build_sample_pack(source);
    let provider = FixtureProvider::for_source(source.as_bytes());
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&grammar, provider.capabilities(), &plans)
        .expect("sample pack compiles cleanly");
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
        trie_dispatch::factory::new(Off),
        eval,
        Off,
    );
    let exec = ryo_operators::factory::new(&provider, runner, Off);
    let mut scratch = exec.new_scratch();

    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
            ScreenMode::Screened,
        )
        .expect("direct_match executes")
        .hits;
    assert_eq!(hits.len(), expected);
    assert_eq!(provider.parses.get(), 1);
}

#[test]
fn flow_reachability_projects_captured_witness_span() {
    let (flow, query, owner) = composition::build_sample_flow();
    let reach = flow_reachability::factory::new(Off);
    let spans = reach
        .paths(&flow, Count(0), &query, owner)
        .expect("flow graph walks cleanly");
    assert_eq!(spans.len(), 1);
}
