//! External contract tests for `walk_runner` screening and pass orchestration.

use crate::composition::{self, FixtureProvider};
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

#[test]
fn walk_runner_screens_matching_and_non_matching_sources() {
    let source = include_str!("../../fixtures/walk_runner/screen_and_walk/input.txt").trim();
    let (grammar, plans) = composition::build_sample_pack(source);
    let provider = FixtureProvider::for_source(source.as_bytes());
    let program = compiler::factory::new(Off)
        .compile_with_capabilities(&grammar, provider.capabilities(), &plans)
        .expect("sample pack compiles");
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
    let mut scratch = runner.new_scratch();

    assert_eq!(
        runner.screen_file(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        ),
        Flag::Raised
    );
    assert_eq!(
        runner.screen_file(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(b"unrelated".as_slice()),
        ),
        Flag::Lowered
    );
    assert_eq!(provider.parses.get(), 0);
}
