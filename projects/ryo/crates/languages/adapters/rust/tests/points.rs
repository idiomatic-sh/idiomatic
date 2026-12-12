//! Instrumentation points integration test: verifies every `RustPoint` is entered and left in pairs.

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
fn relation_item_contracts() -> Result<(), String> {
    check_item_contracts(support::relations::item_fixtures(), ryo_rust::linked)
}

/// Runs the shared behavioral assertions for every typed member against the chosen provider.
fn check_item_contracts(
    fixtures: Vec<support::relations::RelationFixture>,
    link: impl Fn(
        support::points::PointLog,
    ) -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>,
) -> Result<(), String> {
    use std::{collections::BTreeSet, fs, path::Path};
    use support::points::{Event, PointLog};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let collection = Path::new("src/domain/relations/collections/relations");
    let mut remaining = BTreeSet::new();
    for entry in fs::read_dir(root.join(collection)).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        if entry.path().join("item.rs").is_file() {
            let _inserted = remaining.insert(entry.file_name());
        }
    }
    if fixtures.is_empty() {
        return Err("collection has no registered unit cases".to_owned());
    }
    for fixture in fixtures {
        let folder = fixture.expected.relation;
        if !remaining.remove(std::ffi::OsStr::new(folder)) {
            return Err(format!(
                "{folder}: duplicate case or missing production item"
            ));
        }
        let source = collection.join(folder).join("item.rs");
        let log = PointLog::default();
        let linked = link(log.clone()).map_err(|err| err.to_string())?;
        let shown = format!("{folder}/input.rs");
        let input = fs::read(root.join("tests/fixtures/relations").join(&shown))
            .map_err(|err| err.to_string())?;
        let actual = support::conformance::read_catalog_fixture(
            &linked,
            fixture.relation,
            &shown,
            &input,
            &mut BTreeSet::new(),
        )?;
        if fixture.expected.rows.is_empty() || actual != fixture.expected.rows {
            return Err(format!(
                "{folder}: decoded rows {actual:?}, expected {:?}",
                fixture.expected.rows
            ));
        }
        let events = log.snapshot()?;
        let entries: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Enter(name, file)
                    if name.rsplit('.').next() == Some("fill")
                        && Path::new(file).ends_with(&source) =>
                {
                    Some((*name, *file))
                }
                Event::Enter(..) | Event::Leave(..) => None,
            })
            .collect();
        let [point] = entries.as_slice() else {
            return Err(format!(
                "{folder}: expected one production item entry on the root kit, observed {entries:?}"
            ));
        };
        let leaves = events
            .iter()
            .filter(|event| matches!(event, Event::Leave(start, _) if start == point))
            .count();
        if leaves != 1 {
            return Err(format!(
                "{folder}: expected one completed item span, observed {leaves}"
            ));
        }
    }
    if remaining.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "production items without a unit contract: {remaining:?}"
        ))
    }
}

/// Removing a typed case leaves its ordinary production item uncovered.
#[test]
fn missing_registration_fails() {
    let mut cases = support::relations::item_fixtures();
    cases.retain(|case| case.relation != ryo_language::Relation::Function);
    let failure =
        check_item_contracts(cases, ryo_rust::linked).expect_err("missing production case");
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
        .find(|case| case.relation == ryo_language::Relation::Function)
        .expect("function fixture");
    case.expected.rows[0][1] = support::contract::Cell::Name("wrong reference".to_owned());
    let failure = check_item_contracts(cases, ryo_rust::linked).expect_err("corrupt oracle");
    assert!(failure.starts_with("function: decoded rows"), "{failure}");
}

/// Correct public results alone cannot stand in for a child's use of the caller's recorder.
#[test]
fn substituted_recorder_fails() {
    let failure = check_item_contracts(support::relations::item_fixtures(), |_| {
        ryo_rust::linked(support::points::PointLog::default())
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
    let answer = ryo_language::FactAnswer::Partial(ryo_language::PartialRows {
        cause: "incomplete".to_owned().into(),
        missing: ryo_language::Missing::Any,
    });
    let sink = support::tables_fake::ColumnSink {
        columns: vec![vec![0_u64.into()]],
        ..Default::default()
    };
    let failure =
        support::conformance::validate_fill(ryo_language::Relation::Function, &answer, &sink, 1)
            .expect_err("partial fill with expected data");
    assert!(
        failure.contains("complete answer for the requested columns"),
        "{failure}"
    );
}

/// Surplus columns and trailing cells cannot disappear during row decoding.
#[test]
fn malformed_columns_fail() {
    let answer = ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked);
    let sink = support::tables_fake::ColumnSink {
        columns: vec![vec![0_u64.into()], vec![0_u64.into(); 2]],
        ..Default::default()
    };
    for (width, expected) in [(1, "expected 1 columns"), (2, "column lengths differ")] {
        let failure = support::conformance::validate_fill(
            ryo_language::Relation::Function,
            &answer,
            &sink,
            width,
        )
        .expect_err("malformed columns");
        assert!(failure.contains(expected), "{failure}");
    }
}

/// A registered reference cannot satisfy an implementation that is absent from the collection.
#[test]
fn missing_implementation_fails() {
    let mut cases = support::relations::item_fixtures();
    cases[0].expected.relation = "missing_member";
    let failure = check_item_contracts(cases, ryo_rust::linked).expect_err("absent implementation");
    assert_eq!(
        failure,
        "missing_member: duplicate case or missing production item"
    );
}
