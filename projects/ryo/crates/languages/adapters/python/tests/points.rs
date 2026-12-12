//! Telemetry contract for `ryo_python`: every `PythonPoint` enters and leaves paired and records
//! its associated measurement counts when exercised through `linked(kit)`.

/// Test support owned by this provider.
mod support;

#[test]
fn python_enters_every_point() {
    support::run("points", None, env!("CARGO_MANIFEST_DIR"));
}

/// Every collection-owned public fill must return its independent rows on the root recorder.
#[test]
fn relation_item_contracts() -> Result<(), ryo_replay::ReplayError> {
    check_item_contracts(support::relations::item_fixtures())
}

/// Normalize Python's representative identifiers before comparing its grouped typed expectations.
fn check_item_contracts(
    cases: Vec<support::relations::RelationFixture>,
) -> Result<(), ryo_replay::ReplayError> {
    use ryo_replay::rows::{RowProvider as _, check_item_contracts};
    check_item_contracts(
        cases,
        env!("CARGO_MANIFEST_DIR"),
        |case| {
            let mut rows = case.expected.rows;
            support::conformance::normalize_rows(case.relation, &mut rows);
            (case.expected.relation, case.relation, rows)
        },
        support::replay::Provider::open,
        support::replay::Provider::read,
        support::replay::Provider::expected,
    )
}

/// An otherwise intact grouped oracle cannot silently omit the rows of a secondary input.
#[test]
fn missing_secondary_rows_fail() {
    let mut cases = support::relations::item_fixtures();
    let fixture = cases
        .iter_mut()
        .find(|case| case.relation == ryo_language::Relation::BindingRead)
        .expect("binding read fixture");
    let before = fixture.expected.rows.len();
    fixture.expected.rows.retain(|row| !row.iter().any(|cell| matches!(cell, support::contract::Cell::File(path) if path == "binding_read/aiter.py")));
    assert!(fixture.expected.rows.len() < before && !fixture.expected.rows.is_empty());
    let failure = check_item_contracts(cases).expect_err("missing secondary rows");
    assert!(
        failure.to_string().contains("binding_read: decoded rows"),
        "{failure}"
    );
}
