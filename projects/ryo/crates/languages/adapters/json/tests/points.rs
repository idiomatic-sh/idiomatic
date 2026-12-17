//! Instrumentation points integration test: verifies every JSON point is entered and left in strict LIFO pairs.

use ryo_language::Relation;
use ryo_replay::ReplayError;
use ryo_replay::rows::{RowOracle as _, RowProvider as _};
use support::contract::Cell;
use support::relations::RelationFixture;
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
        expected_rows,
        |kit| Provider::open(Provider, kit),
        Provider::read,
        Provider::expected,
    )
}

/// Project the independent fixture rows for the production item suite.
fn expected_rows(case: RelationFixture) -> (&'static str, Relation, Vec<Vec<Cell>>) {
    (
        case.expected.relation,
        case.relation,
        case.expected.reading.rows,
    )
}

/// Check that the suite rejects a mismatched relation.
fn check_invalid_cases(cases: Vec<RelationFixture>) -> Result<(), ReplayError> {
    ryo_replay::rows::check_item_contracts(
        cases,
        env!("CARGO_MANIFEST_DIR"),
        expected_rows,
        |kit| Provider::open(Provider, kit),
        Provider::read,
        Provider::expected,
    )
}

/// A neighboring fill can return plausible rows but cannot supply the selected child's span.
#[test]
fn sibling_selection_fails() {
    let mut cases = support::relations::item_fixtures();
    let entry = cases
        .iter()
        .find(|case| case.expected.relation == "entry")
        .expect("entry fixture")
        .relation;
    let comment = cases
        .iter_mut()
        .find(|case| case.expected.relation == "comment")
        .expect("comment fixture");
    comment.relation = entry;
    let failure = check_invalid_cases(cases).expect_err("sibling fill");
    assert!(
        failure
            .to_string()
            .contains("comment: expected one production item entry"),
        "{failure}"
    );
}
