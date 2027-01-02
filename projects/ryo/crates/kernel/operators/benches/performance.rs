//! Replay captured operator workloads and verify each component's oracle and production span.

use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::compare::{CompareCompilerReplay, CompareExecutorReplay, CompareReplay};
use suites::direct_match::{
    CompilerReplay, DecisionDagReplay, DirectMatchReplay, EvaluatorReplay, FlowReachabilityReplay,
    MatcherReplay, ScreenerReplay, TokenRootsReplay,
};
use suites::flat_tree_validator::FlatTreeValidatorReplay;
use suites::lexical_scope::LexicalScopeReplay;
use suites::walk_runner::{WalkPassReplay, WalkRunnerReplay};

/// Assemble fixture providers and sample packs for this external caller.
#[path = "../tests/support/composition/factory.rs"]
mod composition;
/// Isolated benchmark and replay suites per top-level service.
mod suites;

/// Replay all 11 captured operator component operations against their frozen fixtures.
fn replay() -> Result<(), ReplayError> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let compare_dir = fixtures.join("compare").join("join");
    let direct_match_dir = fixtures.join("direct_match").join("projection");
    let flat_tree_validator_dir = fixtures.join("flat_tree_validator").join("small");
    let lexical_scope_dir = fixtures.join("lexical_scope").join("small");
    let walk_runner_dir = fixtures.join("walk_runner").join("screen_and_walk");

    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<CompareReplay>(Capture::manifest(&compare_dir))?;
    suite.run::<CompareCompilerReplay>(Capture::manifest(&compare_dir))?;
    suite.run::<CompareExecutorReplay>(Capture::manifest(&compare_dir))?;
    suite.run::<DirectMatchReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<CompilerReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<ScreenerReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<DecisionDagReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<TokenRootsReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<MatcherReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<EvaluatorReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<FlowReachabilityReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<FlatTreeValidatorReplay>(Capture::manifest(&flat_tree_validator_dir))?;
    suite.run::<LexicalScopeReplay>(Capture::manifest(&lexical_scope_dir))?;
    suite.run::<WalkRunnerReplay>(Capture::manifest(&walk_runner_dir))?;
    suite.run::<WalkPassReplay>(Capture::manifest(&walk_runner_dir))?;
    suite.finish()?;
    suites::compare::verify_surface()?;
    suites::direct_match::verify_surface()?;
    suites::flat_tree_validator::verify_surface()?;
    suites::lexical_scope::verify_surface()?;
    suites::walk_runner::verify_surface()?;
    Ok(())
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
