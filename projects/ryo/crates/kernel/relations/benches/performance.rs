//! Replay captured description capability queries.
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::description::DescriptionReplay;

/// Isolated benchmark and replay suites per concept.
mod suites;

/// Replay the captured capability fixture and verify description service operations.
fn replay() -> Result<(), ReplayError> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("description")
        .join("capabilities");
    let manifest = Capture::manifest(&fixture);
    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<DescriptionReplay>(&manifest)?;
    suite.finish()
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
