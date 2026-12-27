//! Replay runner for `idiomatic-sh-ryo-query`.

mod inbound;

use inbound::use_cases::query::QueryReplay;
use ryo_replay::{ReplayError, Suite};
use std::io;
use std::path::Path;

fn main() -> Result<(), ReplayError> {
    let manifest =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/query/small/case.toml");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_with::<QueryReplay, _>(manifest, |kit| {
        ryo_query::factory::new(inbound::use_cases::query::stub_engine(), kit)
    })?;
    suite.finish()
}
