//! Instrumentation points integration test: verifies every Markdown measurement point is entered and left in pairs.

use ryo_replay::{
    ReplayError,
    rows::{RowOracle as _, RowProvider as _},
};
use support::replay::Provider;

/// Test support owned by this provider.
mod support;

#[test]
fn markdown_enters_every_point() {
    assert_eq!(
        support::run("points", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "instrumentation point checks must pass"
    );
}

/// Every collection-owned public fill must return its independent rows on the root recorder.
#[test]
fn relation_item_contracts() -> Result<(), ReplayError> {
    ryo_replay::rows::check_item_contracts(
        support::relations::item_fixtures(),
        env!("CARGO_MANIFEST_DIR"),
        |case| {
            (
                case.expected.relation,
                case.relation,
                case.expected.reading.rows,
            )
        },
        |kit| Provider::open(Provider, kit),
        Provider::read,
        Provider::expected,
    )
}
