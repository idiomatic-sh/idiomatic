//! Replay runner for `idiomatic-sh-ryo-engine`.

use ryo_replay::{ReplayError, Suite};
use std::io;
use std::path::Path;
use suites::execute::ExecuteReplay;

mod suites;

fn main() -> Result<(), ReplayError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/execute/small");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_with::<ExecuteReplay, _>(manifest, |kit| {
        let program = suites::execute::empty_program();
        ryo_engine::factory::new(program, suites::execute::stub_matcher(), kit)
    })?;
    suite.finish()
}
