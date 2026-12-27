//! Replay runner for `idiomatic-sh-ryo-engine`.

use ryo_replay::{ReplayError, Suite};
use std::io;
use std::path::Path;
use suites::execute::ExecuteReplay;

mod suites;

fn main() -> Result<(), ReplayError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/execute/small");
    let mut suite = Suite::from_env(io::stdout())?;
    let program = suites::execute::empty_program()?;
    suite.run_with::<ExecuteReplay, _>(manifest, |kit| {
        ryo_engine::factory::new(program.clone(), suites::execute::stub_matcher(), kit)
    })?;
    suite.finish()
}
