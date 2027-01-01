//! Replay captured structural plan lowering, admissibility, and query builder operations.
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::pattern_lower::PatternLowerReplay;
use suites::pattern_plan::{PatternLowererReplay, PatternPlanReplay};
use suites::query_builder::{BuilderCoreReplay, CompareLowererReplay, QueryBuilderReplay};
use suites::select::{SelectBranchReplay, SelectExprReplay, SelectLowerReplay, SelectReplay};

/// Isolated benchmark and replay suites per concept.
mod suites;

/// Replay the captured fixtures and verify their oracles and production spans.
fn replay() -> Result<(), ReplayError> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("query_builder")
        .join("basic");
    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<PatternPlanReplay>(Capture::manifest(&fixture))?;
    suite.run::<PatternLowerReplay>(Capture::manifest(&fixture))?;
    suite.run::<PatternLowererReplay>(Capture::manifest(&fixture))?;
    suite.run::<CompareLowererReplay>(Capture::manifest(&fixture))?;
    suite.run::<QueryBuilderReplay>(Capture::manifest(&fixture))?;
    suite.run::<BuilderCoreReplay>(Capture::manifest(&fixture))?;
    suite.run::<SelectReplay>(Capture::manifest(&fixture))?;
    suite.run::<SelectLowerReplay>(Capture::manifest(&fixture))?;
    suite.run::<SelectBranchReplay>(Capture::manifest(&fixture))?;
    suite.run::<SelectExprReplay>(Capture::manifest(&fixture))?;
    suite.finish()
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
