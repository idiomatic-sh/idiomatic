//! Replay captured operator workloads and verify each component's oracle and production span.

use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::direct_match::{
    CompilerReplay, DirectMatchReplay, EvaluatorReplay, FlowReachabilityReplay, MatcherReplay,
    ScreenerReplay, TokenRootsReplay, TrieDispatchReplay,
};
use suites::direct_walk::{DirectWalkReplay, FileWalkerReplay};
use suites::walk_runner::{WalkPassReplay, WalkRunnerReplay};

/// Assemble fixture providers and sample packs for this external caller.
#[path = "../tests/support/composition/factory.rs"]
mod composition;
/// Isolated benchmark and replay suites per top-level service.
mod suites;

/// Replay all 13 captured operator component operations against their frozen fixtures.
fn replay() -> Result<(), ReplayError> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let direct_match_dir = fixtures.join("direct_match").join("projection");
    let direct_walk_dir = fixtures.join("direct_walk").join("preorder");
    let walk_runner_dir = fixtures.join("walk_runner").join("screen_and_walk");

    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<DirectMatchReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<CompilerReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<ScreenerReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<TrieDispatchReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<TokenRootsReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<MatcherReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<EvaluatorReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<FlowReachabilityReplay>(Capture::manifest(&direct_match_dir))?;
    suite.run::<DirectWalkReplay>(Capture::manifest(&direct_walk_dir))?;
    suite.run::<FileWalkerReplay>(Capture::manifest(&direct_walk_dir))?;
    suite.run::<WalkRunnerReplay>(Capture::manifest(&walk_runner_dir))?;
    suite.run::<WalkPassReplay>(Capture::manifest(&walk_runner_dir))?;
    suite.finish()?;
    suites::direct_match::verify_surface()?;
    suites::direct_walk::verify_surface()?;
    suites::walk_runner::verify_surface()?;
    Ok(())
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
