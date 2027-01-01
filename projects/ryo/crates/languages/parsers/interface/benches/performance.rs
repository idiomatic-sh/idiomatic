//! Replay runner for `idiomatic-sh-ryo-parser` services (`verification`, `draft`, `tree`, `walk`).

use ryo_replay::{ReplayError, Suite};
use std::io::{self, Error as IoError, Result as IoResult};
use std::path::Path;

mod suites;

fn main() -> IoResult<()> {
    replay().map_err(IoError::other)
}

/// Run registered parser interface replay cases.
fn replay() -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(io::stdout())?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    suites::verification::run(&mut suite, &base.join("verification/small/case.toml"))?;
    suites::draft::run(&mut suite, &base.join("draft/small/case.toml"))?;
    suites::tree::run(&mut suite, &base.join("tree/small/case.toml"))?;
    suites::walk::run(&mut suite, &base.join("walk/small/case.toml"))?;
    suite.finish()
}
