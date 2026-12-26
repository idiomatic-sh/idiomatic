//! Replay captured structural plan lowering operations.
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::pattern_plan::PatternPlanReplay;

/// Isolated benchmark and replay suites per concept.
mod suites;

/// Replay the captured structural fixture and verify its oracle and production span.
fn replay() -> Result<(), ReplayError> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("structural")
        .join("projection");
    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<PatternPlanReplay>(Capture::manifest(&fixture))?;
    suite.finish()
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
