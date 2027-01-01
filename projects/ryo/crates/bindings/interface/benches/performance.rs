//! Replay runner for `idiomatic-sh-ryo-bindings` request validation.

use ryo_replay::{ReplayError, Suite};
use std::io::{self, Error as IoError, Result as IoResult};
use std::path::Path;

mod suites;

fn main() -> IoResult<()> {
    replay().map_err(IoError::other)
}

/// Run registered binding interface replay cases.
fn replay() -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(io::stdout())?;
    let case_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/validation/small/case.toml");
    suites::validation::run(&mut suite, &case_path)?;
    suite.finish()
}
