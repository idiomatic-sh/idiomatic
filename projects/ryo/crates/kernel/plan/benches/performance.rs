//! Replay captured structural and multi-stage plan lowering operations.
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::compare_plan::{CompareLowererReplay, ComparePlanReplay};
use suites::pattern_lower::PatternLowerReplay;
use suites::pattern_plan::{PatternLowererReplay, PatternPlanReplay};
use suites::query_builder::{BuilderCoreReplay, QueryBuilderReplay};

/// Isolated benchmark and replay suites per concept.
mod suites;

/// Replay the captured fixtures and verify their oracles and production spans.
fn replay() -> Result<(), ReplayError> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<PatternPlanReplay>(Capture::manifest(
        &fixtures.join("structural").join("projection"),
    ))?;
    suite.run::<PatternLowerReplay>(Capture::manifest(
        &fixtures.join("structural").join("projection"),
    ))?;
    suite.run::<PatternLowererReplay>(Capture::manifest(
        &fixtures.join("structural").join("projection"),
    ))?;
    suite.run::<ComparePlanReplay>(Capture::manifest(&fixtures.join("compare").join("basic")))?;
    suite
        .run::<CompareLowererReplay>(Capture::manifest(&fixtures.join("compare").join("basic")))?;
    suite.run::<QueryBuilderReplay>(Capture::manifest(
        &fixtures.join("query_builder").join("basic"),
    ))?;
    suite.run::<BuilderCoreReplay>(Capture::manifest(
        &fixtures.join("query_builder").join("basic"),
    ))?;
    suite.finish()
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
