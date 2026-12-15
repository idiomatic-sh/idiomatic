//! Instrumentation points integration test: verifies every JSON point is entered and left in
//! LIFO pairs.

use ryo_replay::ReplayError;
use ryo_replay::rows::RowProvider as _;
use support::replay::Provider;

/// Test support owned by this provider.
mod support;

#[test]
fn json_enters_every_point() {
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
        Provider::open,
        Provider::read,
        Provider::expected,
    )
}
