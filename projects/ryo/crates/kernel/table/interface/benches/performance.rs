//! Replay runner for `idiomatic-sh-ryo-table`.

use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::path::Path;
use suites::table::TableReplay;

mod suites;

fn main() -> Result<(), ReplayError> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/table/small");
    let manifest = Capture::manifest(&dir);
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_with::<TableReplay, _>(&manifest, ryo_table::factory::new)?;
    suite.finish()
}
