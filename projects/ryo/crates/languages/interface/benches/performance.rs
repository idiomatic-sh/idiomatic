//! Register language interface replays.

use ryo_language::walk::concepts::lexical_scope;
use ryo_language::{ByteSpan, Offset};
use ryo_replay::{ReplayError, Suite};
use std::io::{self, Error as IoError, Result as IoResult};
use std::path::Path;
use suites::lexical_scope::LexicalScopeReplay;

mod suites;

fn main() -> IoResult<()> {
    replay().map_err(IoError::other)
}

/// Run registered language interface replay cases.
fn replay() -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(io::stdout())?;
    let linked = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/linked");
    replay_lexical_scope(&mut suite, &linked)?;
    suite.finish()
}

/// Exercise the shared arena-indexed lexical scope service replay.
fn replay_lexical_scope(suite: &mut Suite, linked: &Path) -> Result<(), ReplayError> {
    let span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(100_u32),
    };
    suite.run_with::<LexicalScopeReplay, _>(linked.join("lexical_scope/case.toml"), |kit| {
        lexical_scope::factory::new(
            kit.at_point(
                "ryo_language::walk::concepts::lexical_scope::service::LexicalScopeService.query",
            ),
            span,
        )
    })
}
