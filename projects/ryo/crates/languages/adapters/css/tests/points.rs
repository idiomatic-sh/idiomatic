//! Instrumentation points integration test: verifies every CSS point is entered and left in strict LIFO pairs.

/// Test support owned by this provider.
mod support;

#[test]
fn css_enters_every_point() {
    assert_eq!(
        support::run("points", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "instrumentation point checks must pass"
    );
}

/// Every collection-owned public fill must return its independent rows on the root recorder.
#[test]
fn relation_item_contracts() -> Result<(), ryo_replay::ReplayError> {
    check_item_contracts(support::relations::item_fixtures())
}

/// Exercise the ordinary CSS selection with its independently declared rows.
fn check_item_contracts(
    cases: Vec<support::relations::RelationFixture>,
) -> Result<(), ryo_replay::ReplayError> {
    use ryo_replay::rows::{RowProvider as _, check_item_contracts};
    check_item_contracts(
        cases,
        env!("CARGO_MANIFEST_DIR"),
        |case| {
            (
                case.expected.relation,
                case.relation,
                case.expected.reading.rows,
            )
        },
        support::replay::Provider::open,
        support::replay::Provider::read,
        support::replay::Provider::expected,
    )
}

/// A neighboring fill can return plausible rows but cannot supply the selected child's span.
#[test]
fn sibling_selection_fails() {
    let mut cases = support::relations::item_fixtures();
    let reference = cases
        .iter()
        .find(|case| case.expected.relation == "reference")
        .expect("reference fixture")
        .relation;
    let comment = cases
        .iter_mut()
        .find(|case| case.expected.relation == "comment")
        .expect("comment fixture");
    comment.relation = reference;
    let failure = check_item_contracts(cases).expect_err("sibling fill");
    assert!(
        failure
            .to_string()
            .contains("comment: expected one production item entry"),
        "{failure}"
    );
}

/// Even a genuine comment fill on the right kit cannot impersonate another provider's item.
#[test]
fn same_member_in_another_provider_fails() {
    use ryo_replay::rows::{RowProvider as _, check_item_contracts};
    let comment = support::relations::item_fixtures()
        .into_iter()
        .find(|case| case.expected.relation == "comment")
        .expect("comment fixture");
    let failure = check_item_contracts(
        vec![comment],
        concat!(env!("CARGO_MANIFEST_DIR"), "/../html"),
        |case| {
            (
                case.expected.relation,
                case.relation,
                case.expected.reading.rows,
            )
        },
        support::replay::Provider::open,
        |port, selection, _, _| {
            support::replay::Provider::read(
                port,
                selection,
                "comment/input.css",
                include_bytes!("fixtures/relations/comment/input.css"),
            )
        },
        support::replay::Provider::expected,
    )
    .expect_err("CSS cannot cover HTML's comment item");
    let message = failure.to_string();
    assert!(
        message.contains("expected first production entry"),
        "{message}"
    );
    assert!(message.contains("html/src/domain/relations"), "{message}");
    assert!(message.contains("css/src/domain/relations"), "{message}");
}
