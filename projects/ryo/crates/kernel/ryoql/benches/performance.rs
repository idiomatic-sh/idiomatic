//! Replay captured structural RyoQL parsing and lexical token operations.
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult};
use std::path::Path;
use suites::pattern::{PatternParserReplay, PatternReplay};
use suites::query_tokens::QueryTokensReplay;

/// Isolated benchmark and replay suites per concept.
mod suites;

/// Replay the captured structural fixture and verify all component operations.
fn replay() -> Result<(), ReplayError> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("structural")
        .join("projection");
    let manifest = Capture::manifest(&fixture);
    let mut suite = Suite::from_env(io::stdout().lock())?;
    suite.run::<PatternReplay>(&manifest)?;
    suite.run::<PatternParserReplay>(&manifest)?;
    suite.run::<QueryTokensReplay>(&manifest)?;
    suite.finish()
}

fn main() -> IoResult<()> {
    replay().map_err(Error::other)
}
