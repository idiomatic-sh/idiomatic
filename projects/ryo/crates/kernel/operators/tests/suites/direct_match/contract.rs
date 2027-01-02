//! External contract tests for `direct_match` compilation, execution, and CFG reachability.

use crate::composition::{self, FixtureProvider};
use instrumentation::Off;
use ryo_language::Count;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use ryo_operators::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort as _;
use ryo_operators::direct_match::schema::FileContext;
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
        decision_dag::factory::new(Off),
        eval,
        ryo_operators::lexical_scope::factory::new(Off),

        ryo_operators::flat_tree_validator::factory::new(Off),
        Off,);
    let mut exec = ryo_operators::factory::new(&provider, runner, Off);

    let hits = exec
        .execute(
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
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
    assert_eq!(spans.0.len(), 1);
    let calls_provider = composition::build_calls_provider(owner, &[owner]);
    assert_eq!(calls_provider.parses.get(), 0);
    let tokens_provider = composition::build_ident_tokens_provider(owner, &[owner]);
    assert_eq!(tokens_provider.parses.get(), 0);
}
