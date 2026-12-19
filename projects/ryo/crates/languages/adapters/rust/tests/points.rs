//! Instrumentation points integration test: verifies every Rust point is entered and left in pairs.

use ryo_language::Missing;
use ryo_language::Relation;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_replay::rows::{RowOracle as _, RowProvider as _};
use ryo_replay::{ComponentKit, RecordingKit, ReplayError};
use support::contract::{Cell, FixtureLanguage};
use support::relations::RelationFixture;
use support::replay::Provider;
use support::tables_fake::ColumnSink;

/// Test support owned by this provider.
mod support;

#[test]
fn rust_enters_every_point() {
    assert_eq!(
        support::run("points", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "instrumentation point checks must pass"
    );
}

/// Each production member receives the root kit and returns its independently specified rows.
#[test]
fn relation_item_contracts() -> Result<(), ReplayError> {
    ryo_replay::rows::check_item_contracts(
        support::relations::item_fixtures(),
        env!("CARGO_MANIFEST_DIR"),
        expected_rows,
        FixtureLanguage::linked,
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

/// Run a deliberately altered fixture or link through the production contract.
fn check_invalid_cases<W, P>(
    fixtures: Vec<RelationFixture>,
    link: impl Fn(ComponentKit) -> Result<LanguageConnection<W, P>, FixedNamesError>,
) -> Result<(), String>
where
    W: WalkEngineServicePort,
    P: LinkedServicePort,
{
    ryo_replay::rows::check_item_contracts(
        fixtures,
        env!("CARGO_MANIFEST_DIR"),
        expected_rows,
        link,
        Provider::read,
        Provider::expected,
    )
    .map_err(|err| err.to_string())
}

/// Removing a typed case leaves its ordinary production item uncovered.
#[test]
fn missing_registration_fails() {
    let mut cases = support::relations::item_fixtures();
    cases.retain(|case| case.relation != Relation::Function);
    let failure =
        check_invalid_cases(cases, FixtureLanguage::linked).expect_err("missing production case");
    assert_eq!(
        failure,
        "production items without a unit contract: {\"function\"}"
    );
}

/// Replacing a cell preserves row dimensions and each real child's call, but changes the answer.
#[test]
fn changed_reference_fails() {
    let mut cases = support::relations::item_fixtures();
    let case = cases
        .iter_mut()
        .find(|case| case.relation == Relation::Function)
        .expect("function fixture");
    case.expected.reading.rows[0][1] = Cell::Name("wrong reference".to_owned());
    let failure = check_invalid_cases(cases, FixtureLanguage::linked).expect_err("corrupt oracle");
    assert!(failure.starts_with("function: decoded rows"), "{failure}");
}

/// Correct public results alone cannot stand in for a child's use of the caller's recorder.
#[test]
fn substituted_recorder_fails() {
    let failure = check_invalid_cases(support::relations::item_fixtures(), |_| {
        FixtureLanguage::linked(RecordingKit::default().component())
    })
    .expect_err("substituted recorder");
    assert!(
        failure.contains("expected one production item entry on the root kit"),
        "{failure}"
    );
}

/// A complete set of cells must not mask a partial provider outcome.
#[test]
fn partial_answer_fails() {
    let answer = FactAnswer::Partial(PartialRows {
        origin: PartialOrigin::Unspecified,
        cause: "incomplete".to_owned().into(),
        missing: Missing::Any,
    });
    let sink = ColumnSink {
        columns: vec![vec![0_u64.into()]],
        ..Default::default()
    };
    let failure = support::conformance::validate_fill(Relation::Function, &answer, &sink, 1)
        .expect_err("partial fill with expected data");
    assert!(
        failure.contains("expected Answered(Asked) for the requested columns"),
        "{failure}"
    );
}

/// Surplus columns and trailing cells cannot disappear during row decoding.
#[test]
fn malformed_columns_fail() {
    let answer = FactAnswer::Answered(FillExtent::Asked);
    let sink = ColumnSink {
        columns: vec![vec![0_u64.into()], vec![0_u64.into(); 2]],
        ..Default::default()
    };
    for (width, expected) in [(1, "expected 1 columns"), (2, "column lengths differ")] {
        let failure =
            support::conformance::validate_fill(Relation::Function, &answer, &sink, width)
                .expect_err("malformed columns");
        assert!(failure.contains(expected), "{failure}");
    }
}

/// A registered reference cannot satisfy an implementation that is absent from the collection.
#[test]
fn missing_implementation_fails() {
    let mut cases = support::relations::item_fixtures();
    cases[0].expected.relation = "missing_member";
    let failure =
        check_invalid_cases(cases, FixtureLanguage::linked).expect_err("absent implementation");
    assert_eq!(
        failure,
        "missing_member: duplicate case or missing production item"
    );
}
