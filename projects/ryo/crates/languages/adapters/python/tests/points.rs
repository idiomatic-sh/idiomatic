//! Telemetry contract for `ryo_python`: every Python point enters and leaves paired and records
//! its associated measurement counts when exercised through the provider factory.

use ryo_language::Relation;
use ryo_python::settings::{PythonTargetVersion, Settings};
use ryo_replay::rows::{RowOracle as _, RowProvider as _};
use ryo_replay::{RecordingKit, ReplayError};
use support::contract::FixtureLanguage;
use support::relations::RelationFixture;
use support::replay::{Provider, Python37};
use support::tables_fake::Cell;

/// Test support owned by this provider.
mod support;

#[test]
fn python_enters_every_point() {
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

/// Normalize representative identifiers before comparing Python’s grouped expectations.
fn expected_rows(case: RelationFixture) -> (&'static str, Relation, Vec<Vec<Cell>>) {
    let mut rows = case.expected.reading.rows;
    support::tables_fake::normalize_rows(case.relation, &mut rows);
    (case.expected.relation, case.relation, rows)
}

/// Run an incomplete fixture through the same production contract.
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

/// An otherwise intact grouped oracle cannot silently omit the rows of a secondary input.
#[test]
fn missing_secondary_rows_fail() {
    let mut cases = support::relations::item_fixtures();
    let fixture = cases
        .iter_mut()
        .find(|case| case.relation == Relation::BindingRead)
        .expect("binding read fixture");
    let before = fixture.expected.reading.rows.len();
    fixture.expected.reading.rows.retain(|row| {
        !row.iter()
            .any(|cell| matches!(cell, Cell::File(path) if path == "binding_read/aiter.py"))
    });
    assert!(
        fixture.expected.reading.rows.len() < before && !fixture.expected.reading.rows.is_empty()
    );
    let failure = check_invalid_cases(cases).expect_err("missing secondary rows");
    assert!(
        failure.to_string().contains("binding_read: decoded rows"),
        "{failure}"
    );
}

/// The same well-formed type alias distinguishes two valid linked configurations.
#[test]
fn parser_target_controls_the_captured_diagnostic() -> Result<(), ReplayError> {
    let shown = "python37/input.py";
    let input = include_bytes!("fixtures/python37/input.txt");
    let expected = Python37::expected(Relation::SyntaxError, Some(shown))?;
    assert_eq!(expected.len(), 1, "type alias must diagnose on Python 3.7");
    for (target, rows) in [
        (PythonTargetVersion::Py37, expected),
        (PythonTargetVersion::Py313, Vec::new()),
    ] {
        let linked = FixtureLanguage::with(RecordingKit::default().component(), |kit| {
            support::contract::configured_provider(kit, Settings::new(target))
        })
        .map_err(|error| ReplayError::new(error.to_string()))?;
        assert_eq!(
            Python37::read(&linked, Relation::SyntaxError, shown, input)?,
            rows,
            "diagnostics for {target:?}"
        );
    }
    Ok(())
}
