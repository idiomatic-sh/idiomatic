//! The generic row oracle must compare decoded values even when the shape and counts agree.
use crate::{
    OperationId, OracleChecks, ReplayCase as _, ReplayError,
    rows::{CapturedRows, RowOracle, RowProvider, RowSelection},
};

#[test]
fn file_counts_survive_recording_and_component_selection() {
    use instrumentation::{Instruments, MeasurementCount};
    fn emit(kit: &impl Instruments) {
        let start = kit.enter("syntax.stream".into());
        kit.leave(
            start,
            &[
                MeasurementCount {
                    name: "lexemes_scanned".into(),
                    value: 7.into(),
                },
                MeasurementCount {
                    name: "tokens_delivered".into(),
                    value: 3.into(),
                },
                MeasurementCount {
                    name: "subtrees_skipped".into(),
                    value: 0.into(),
                },
            ],
        );
    }
    let recorder = crate::RecordingKit::default();
    for selected in [false, true] {
        recorder.begin_sample();
        if selected {
            emit(&recorder.at_point("syntax.stream"));
        } else {
            emit(&recorder);
        }
        let observed = recorder.observations().expect("completed stream");
        let counts =
            &observed.points[&crate::artifacts::RecordedName("syntax.stream".into())].counts;
        assert_eq!(counts.calls.0, 1);
        assert_eq!(counts.named.len(), 3);
        for (name, expected) in [
            ("lexemes_scanned", 7),
            ("tokens_delivered", 3),
            ("subtrees_skipped", 0),
        ] {
            assert_eq!(
                u64::from(counts.named[&crate::artifacts::RecordedName(name.into())]),
                expected
            );
        }
    }
}

#[derive(Default)]
struct Columns;
impl RowOracle for Columns {
    type Selection = ();

    type Cell = u8;

    fn expected((): (), _file: Option<&str>) -> Result<Vec<Vec<u8>>, ReplayError> {
        Ok(vec![vec![1, 2]])
    }
}

impl RowProvider<crate::ComponentKit> for Columns {
    fn read(
        _: &crate::ComponentKit,
        (): (),
        _shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<u8>>, ReplayError> {
        Ok(vec![bytes.to_vec()])
    }
}

struct ReadColumns;
impl RowSelection<crate::ComponentKit> for ReadColumns {
    type Provider = Columns;
    const OPERATION: OperationId = OperationId::new("columns");
    const SELECTION: () = ();
    const INPUT: &'static str = "input";
    const SHOWN: &'static str = "columns/input";
    const EXPECTED_SOURCE: &'static [u8] = b"";
}

#[test]
fn changing_one_cell_fails_even_when_all_rows_and_widths_match() {
    let expected = Columns::expected((), None).expect("authored rows");
    let mut state = (crate::RecordingKit::default().lending(), vec![1, 3]);
    let actual = CapturedRows::<ReadColumns, crate::ComponentKit>::run(&mut state);
    let mut checks = OracleChecks::default();
    CapturedRows::<ReadColumns, crate::ComponentKit>::verify(&expected, actual, &mut checks);
    assert!(
        checks.finish().is_err(),
        "the changed second cell must fail"
    );
}

#[test]
fn malformed_columns_cannot_be_decoded() {
    let columns = [vec![1_u8, 2], vec![3_u8]];
    let error = super::rows::validate_fill("selection", &true, &true, &columns, 2)
        .expect_err("unequal column lengths");
    assert!(error.to_string().contains("column lengths differ"));
}

#[test]
fn an_empty_registry_fails_before_loading_inputs() {
    let error = super::rows::check_item_contracts(
        Vec::new(),
        env!("CARGO_MANIFEST_DIR"),
        |(): ()| ("missing", (), vec![vec![0]]),
        Ok::<_, ReplayError>,
        Columns::read,
        Columns::expected,
    )
    .expect_err("empty registry");
    assert!(error.to_string().contains("no registered unit cases"));
}

/// Isolating a point keeps its production origin even when another operation wraps it.
#[test]
fn selecting_a_nested_point_preserves_its_source_and_counts() {
    use instrumentation::{Instruments as _, PointName};
    let recorder = crate::RecordingKit::default();
    let kit = recorder.at_point("nested");
    kit.measure(PointName::from("outer"), || {
        let start = kit.enter(PointName::from("nested"));
        kit.measure(PointName::from("sibling"), || ());
        kit.leave(start, &[]);
    });
    let snapshot = recorder.observations().expect("balanced recording");
    assert!(snapshot.component_elapsed.is_some());
    assert_eq!(snapshot.first_entry, Some(file!()));
    assert_eq!(snapshot.points.len(), 1);
    assert_eq!(
        snapshot.points[&crate::artifacts::RecordedName("nested".into())]
            .counts
            .calls
            .0,
        1
    );
    recorder.begin_sample();
    kit.measure(PointName::from("sibling"), || ());
    assert!(recorder.observations().is_err(), "missing selected span");

    recorder.begin_sample();
    kit.measure(PointName::from("nested"), || ());
    kit.measure(PointName::from("nested"), || ());
    let Err(error) = recorder.observations() else {
        panic!("two selected spans cannot price a single dispatch");
    };
    assert!(error.to_string().contains("observed 2"), "{error}");
}

struct Classify;
impl super::rows::PathQuery<crate::ComponentKit> for Classify {
    type Provider = Columns;
    const OPERATION: OperationId = OperationId::new("classify");
    const POINT: &'static str = "reader.classify";
    const REFERENCE: &'static str = "expected.txt";

    fn classify(port: &crate::ComponentKit, _path: &str) -> &'static str {
        use instrumentation::Instruments as _;
        port.measure(Self::POINT.into(), || "source")
    }
}

#[test]
fn a_successful_path_query_with_the_wrong_role_fails() {
    use super::rows::CapturedPath;
    let mut state = (
        crate::RecordingKit::default().at_point("reader.classify"),
        "nested/manifest".to_owned(),
    );
    let actual = CapturedPath::<Classify, crate::ComponentKit>::run(&mut state);
    let mut checks = OracleChecks::default();
    CapturedPath::<Classify, crate::ComponentKit>::verify(
        &"configuration".to_owned(),
        actual,
        &mut checks,
    );
    assert!(checks.finish().is_err());
}

#[test]
fn a_fallible_service_and_its_item_can_be_selected_independently() {
    use instrumentation::Instruments as _;
    for selected in ["service", "item"] {
        let recorder = crate::RecordingKit::default();
        let kit = if selected == "service" {
            recorder.at_point("service")
        } else {
            recorder.component()
        };
        let call = || {
            kit.measure_result("service".into(), || {
                kit.measure("item".into(), || Err::<(), _>("invalid input"))
            })
        };
        assert_eq!(call(), Err("invalid input"));
        let snapshot = recorder.observations().expect("one completed call");
        assert!(snapshot.component_elapsed.is_some());
        assert_eq!(snapshot.first_entry, Some(file!()));
        assert_eq!(snapshot.points.len(), 1);
        let point = &snapshot.points[&crate::artifacts::RecordedName(selected.into())];
        assert_eq!(point.counts.calls.0, 1);
        assert_eq!(
            point.counts.outcomes.len(),
            usize::from(selected == "service")
        );
        recorder.begin_sample();
        assert!(call().is_err());
        assert!(call().is_err());
        assert!(recorder.observations().is_err());
    }
}

/// Validate the physical artifact even when the provider needs a different logical name.
#[test]
fn manifest_names_are_recovered_only_after_authentication() {
    use crate::{Capture, rows::manifest_input};
    let root = std::env::temp_dir().join(format!("ryo-manifest-input-{}", std::process::id()));
    std::fs::create_dir_all(root.join("sample")).expect("create capture directory");
    let source = r#"
corpus_revision = "unit-contract"
engine_revision = "unit-contract"
[[files]]
path = "sample/package.json.fixture"
roles = ["input", "expected"]
sha256 = "a6fb08fda1acb957b6116bd37811a1fe41a01611c0631edbf786d6889a27a55c"
"#;
    let bytes = b"{\n";
    std::fs::write(root.join("sample/package.json.fixture"), bytes).expect("write fixture");
    let manifest = Capture::manifest(&root);
    std::fs::write(&manifest, source).expect("write manifest");
    let capture = Capture::load(&manifest).expect("verified sample");
    std::fs::remove_dir_all(root).expect("remove sample");
    let replay = Some((&capture, "sample"));
    let stored = "package.json.fixture";
    assert_eq!(
        manifest_input(replay, stored.into(), bytes).expect("authenticated input"),
        "package.json"
    );
    let missing =
        manifest_input(replay, "package.json".into(), bytes).expect_err("unregistered name");
    assert!(missing.contains("missing capture file sample/package.json"));
    let changed = manifest_input(replay, stored.into(), b"{}").expect_err("changed bytes");
    assert!(changed.contains("changed during preparation: sample/package.json.fixture"));
    assert_eq!(
        manifest_input(None, stored.into(), bytes).expect("ordinary fixture"),
        stored
    );
}

#[test]
fn a_lent_component_must_enclose_every_recorded_point() {
    use instrumentation::Instruments as _;
    let recorder = crate::RecordingKit::default();
    let kit = recorder.component();
    kit.measure("item.fill".into(), || {
        let child = kit.enter("child".into());
        kit.leave(child, &[]);
    });
    let snapshot = recorder.observations().expect("one enclosing fill");
    assert_eq!(snapshot.points.len(), 2);
    assert!(snapshot.component_elapsed.is_some());

    recorder.begin_sample();
    recorder.measure("outside".into(), || kit.measure("item.fill".into(), || ()));
    let Err(error) = recorder.observations() else {
        panic!("an inner component cannot price the enclosing operation");
    };
    assert!(error.to_string().contains("enclose"), "{error}");
}

#[test]
fn only_the_selected_leaf_claims_a_clock_and_its_caller() {
    use instrumentation::{Instruments as _, PointName};
    let recorder = crate::RecordingKit::default();
    let lookup = PointName::from("lookup");
    let other = PointName::from("other");
    let kit = recorder.at_point("lookup");
    let mut calls = Vec::new();
    let answer = kit.measure(other, || {
        kit.measure_leaf(other, || calls.push("other"));
        kit.measure_leaf(lookup, || {
            calls.push("lookup");
            Err::<(), _>("missing")
        })
    });
    assert_eq!(calls, ["other", "lookup"]);
    assert_eq!(answer, Err("missing"));
    let snapshot = recorder.observations().expect("single leaf call");
    assert_eq!(snapshot.first_entry, Some(file!()));
    assert!(snapshot.component_elapsed.is_some());
    assert_eq!(snapshot.points.len(), 1);
    assert!(
        snapshot
            .points
            .contains_key(&crate::artifacts::RecordedName("lookup".into()))
    );

    recorder.begin_sample();
    kit.measure_leaf(other, || ());
    assert!(recorder.observations().is_err(), "missing selected leaf");
    recorder.begin_sample();
    for _ in 0_u8..2 {
        kit.measure_leaf(lookup, || ());
    }
    assert!(recorder.observations().is_err(), "duplicate selected leaf");
}

#[test]
fn leaf_does_not_consume_the_enclosing_component_dispatch() {
    use instrumentation::{Instruments as _, PointName};
    let recorder = crate::RecordingKit::default();
    let kit = recorder.component();
    let answer = kit.measure(PointName::from("parent"), || {
        kit.measure_leaf(PointName::from("lookup"), || 37_u32)
    });
    assert_eq!(answer, 37_u32);
    let snapshot = recorder.observations().expect("single parent dispatch");
    assert!(snapshot.component_elapsed.is_some());
    assert_eq!(snapshot.points.len(), 1);
    assert!(
        snapshot
            .points
            .contains_key(&crate::artifacts::RecordedName("parent".into()))
    );
}

#[test]
fn only_the_dispatched_fill_owns_the_worker_dictionary_calls() {
    use instrumentation::Instruments as _;
    // A child uses ordinary measurement even when setup and the fill share the same kit.
    struct Dictionary(crate::ComponentKit);
    impl Dictionary {
        fn find(&self, spelling: &[u8]) -> Option<usize> {
            self.0.measure("symbols.find".into(), || {
                [b"known".as_slice()]
                    .iter()
                    .position(|word| *word == spelling)
            })
        }
    }

    let recorder = crate::RecordingKit::default();
    let kit = recorder.lending();
    let words = Dictionary(kit.clone());
    let lookup = || words.find(b"absent");
    let dispatch = || kit.measure_component("item.fill".into(), &[], lookup);

    recorder.begin_sample();
    assert_eq!(lookup(), None);
    assert!(
        recorder.observations().is_err(),
        "setup cannot stand in for a fill"
    );
    assert_eq!(dispatch(), None);
    assert_eq!(lookup(), None);
    let observed = recorder
        .observations()
        .expect("one fill with one child lookup");
    assert_eq!(observed.first_entry, Some(file!()));
    assert_eq!(observed.points.len(), 2);
    for name in ["item.fill", "symbols.find"] {
        assert_eq!(
            observed.points[&crate::artifacts::RecordedName(name.into())]
                .counts
                .calls
                .0,
            1
        );
    }
    assert_eq!(dispatch(), None);
    let Err(failure) = recorder.observations() else {
        panic!("duplicate fill accepted");
    };
    assert!(failure.to_string().contains("observed 2"), "{failure}");
}

#[test]
fn typed_provider_setup_cannot_supply_the_measured_query() {
    use super::rows::{CapturedPath, bind};
    use instrumentation::Instruments as _;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static OPENED: AtomicUsize = AtomicUsize::new(0);
    let before = OPENED.load(Ordering::Relaxed);
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/typed-path/case.toml");
    let mut output = Vec::new();
    let mut suite = crate::Suite::from_args(["--samples", "2"], &mut output).expect("suite");
    let bind_port = bind(|Columns, kit| {
        let _before = OPENED.fetch_add(1, Ordering::Relaxed);
        // The same selected point occurs during preparation and once in the
        // query. Recording setup would violate the exact single-call reference.
        kit.measure("reader.classify".into(), || ());
        Ok(kit)
    });
    suite
        .run_with::<CapturedPath<Classify, _>, _>(&manifest, bind_port)
        .expect("run typed path");
    suite
        .finish()
        .expect("only the query contributes a measurement");
    assert_eq!(OPENED.load(Ordering::Relaxed) - before, 2);
}
