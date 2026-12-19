//! Exercise the actual Ryo instrumentation and registration boundaries.
use crate::{Capture, OperationId, Preparation, RecordingKit, ReplayCase, ReplayError, Suite};
use instrumentation::{Instruments as _, PointName};
use std::path::Path;

struct Read;

impl ReplayCase<RecordingKit> for Read {
    const OPERATION: OperationId = OperationId::new("sample");
    type Prepared = ();
    type Expected = ();
    type Output<'a> = ();
    fn prepare(_: &Capture, _kit: RecordingKit) -> Result<Preparation<(), ()>, ReplayError> {
        Ok(Preparation {
            prepared: (),
            expected: (),
        })
    }
    fn run((): &mut ()) {}
    fn verify<'a>((): &(), (): (), checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("unit-output", Ok(()));
    }
}

#[test]
fn binds_the_real_instruments_contract() {
    let mut output = Vec::new();
    let mut suite =
        Suite::from_args(["--list"], &mut output).expect("parse the actual runner arguments");
    suite
        .run::<Read>(Path::new("unused"))
        .expect("register the typed case");
    suite.finish().expect("the registration matched");
    assert_eq!(output, b"sample\n");
    let kit = RecordingKit::default();
    let point = PointName::from("sample.point");
    let start = kit.enter(point);
    kit.leave(
        start,
        &[
            instrumentation::MeasurementCount {
                name: "files_scanned".into(),
                value: 17.into(),
            },
            instrumentation::MeasurementCount {
                name: "files_skipped".into(),
                value: 3.into(),
            },
        ],
    );
    let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture =
        Capture::load(&Capture::manifest(&fixture_dir)).expect("read independent point data");
    kit.verify_points(&capture, Read::OPERATION)
        .expect("the facade preserved point identity and both caller-defined counts");
    kit.outcome(point, "unexpected".into());
    assert!(kit.verify_points(&capture, Read::OPERATION).is_err());
    let only_outcome = RecordingKit::default();
    only_outcome.outcome(point, "complete".into());
    let operation = OperationId::new("sample.outcomes");
    only_outcome
        .verify_points(&capture, operation)
        .expect("one outcome on a point without a span");
    only_outcome.outcome(point, "complete".into());
    assert!(only_outcome.verify_points(&capture, operation).is_err());
    assert_eq!(
        Suite::from_env(std::io::sink()).is_ok(),
        Suite::from_args(std::env::args_os().skip(1), std::io::sink()).is_ok()
    );
}

#[test]
fn verifies_the_complete_set_of_tool_defined_counts() {
    use instrumentation::MeasurementCount;
    let point = PointName::from("sample.point");
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("load independent counts");
    let scanned = MeasurementCount {
        name: "files_scanned".into(),
        value: 17.into(),
    };
    let skipped = MeasurementCount {
        name: "files_skipped".into(),
        value: 3.into(),
    };
    let extra = MeasurementCount {
        name: "bytes_read".into(),
        value: 0.into(),
    };
    for wrong in [
        vec![scanned],
        vec![scanned, skipped, extra],
        vec![
            MeasurementCount {
                value: 3.into(),
                ..scanned
            },
            MeasurementCount {
                value: 17.into(),
                ..skipped
            },
        ],
        vec![
            scanned,
            skipped,
            MeasurementCount {
                value: 0.into(),
                ..scanned
            },
        ],
    ] {
        let kit = RecordingKit::default();
        kit.leave(kit.enter(point), &wrong);
        assert!(kit.verify_points(&capture, Read::OPERATION).is_err());
    }
    let kit = RecordingKit::default();
    kit.leave(kit.enter(point), &[skipped, scanned]);
    kit.verify_points(&capture, Read::OPERATION)
        .expect("order is immaterial; names carry units");
}

#[test]
fn django_adapter_records_one_build_and_rejects_an_empty_observation() {
    use crate::{index_span, verify_snapshot};
    use instrumentation::{Off, recording::Recorder};
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/instruments/django-index-build");
    let capture =
        Capture::load(&Capture::manifest(&directory)).expect("verify the original Django capture");
    let input = index_span::restore(&capture).expect("decode one observed Ryo build");
    assert_eq!(
        capture
            .operation_count(index_span::OFF_REPLAY)
            .expect("one timed call"),
        1
    );
    index_span::IndexSpan::new(Off).dispatch(&input);
    let recorder = Recorder::default();
    let empty = recorder.snapshot().expect("empty recorder");
    assert!(verify_snapshot(&capture, index_span::REFERENCE, &empty).is_err());
    index_span::IndexSpan::new(recorder.clone()).dispatch(&input);
    let completed = recorder.snapshot().expect("complete recording");
    verify_snapshot(&capture, index_span::REFERENCE, &completed)
        .expect("one build with 1,043 rows in each direction");
}

/// Check the public stock comparison rejects identity and truncated input before measuring.
#[cfg(feature = "paired-inputs")]
#[test]
fn refuses_an_identical_source_or_interrupted_stock_request() -> std::io::Result<()> {
    use crate::benches::{comparison, worker};
    let receipt = comparison::receipt_directory()?;
    let error = comparison::qualify(&["one"], 256, &receipt, &receipt, &receipt).unwrap_err();
    std::fs::remove_dir(receipt)?;
    assert!(error.to_string().contains("distinct source binaries"));
    let interrupted = worker::run(&["one"], 256, "bench", std::io::empty()).unwrap_err();
    assert_eq!(interrupted.kind(), std::io::ErrorKind::UnexpectedEof);
    Ok(())
}

/// A relative filename denotes the caller's file, even when a command of that name exists on PATH.
#[cfg(all(feature = "paired-inputs", target_os = "linux"))]
#[test]
fn comparison_runs_the_resolved_relative_file() -> std::io::Result<()> {
    use crate::benches::comparison;
    let receipt = comparison::receipt_directory()?;
    let result = comparison::qualify(&["one"], 8, Path::new("Cargo.toml"), &receipt, &receipt);
    let errors = std::fs::read_to_string(receipt.join("reference-stock.stderr"))?;
    std::fs::remove_dir_all(receipt)?;
    assert!(result.is_err());
    assert!(
        errors.contains(
            Path::new("Cargo.toml")
                .canonicalize()?
                .to_string_lossy()
                .as_ref()
        )
    );
    Ok(())
}

#[test]
fn component_requires_its_own_first_measured_entry_and_reference_counts() {
    let manifest =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point/case.toml");
    let capture = Capture::load(&manifest).expect("load component capture");
    let kit = RecordingKit::default();
    let point = PointName::from("component.read");
    let prepared = kit.enter(point);
    kit.leave(prepared, &[]);
    kit.begin_sample();
    assert!(
        kit.verify_points(&capture, OperationId::new("component-read"))
            .is_err()
    );
    let entered = kit.enter(point);
    kit.leave(entered, &[]);
    kit.verify_points(&capture, OperationId::new("component-read"))
        .expect("the component produced its reference count");
    let wrong_source = kit
        .verify_points(&capture, OperationId::new("wrong-component"))
        .expect_err("a different component's point must fail");
    assert!(wrong_source.to_string().contains("component-entry"));
    let count_drift = kit
        .verify_points(&capture, OperationId::new("extra-calls"))
        .expect_err("an unexpected change in work must fail");
    assert!(count_drift.to_string().contains("calls"));
}

/// A deliberately broken registration that touches the component only during verification.
struct VerifierOnly;

impl ReplayCase<RecordingKit> for VerifierOnly {
    const OPERATION: OperationId = OperationId::new("verifier-only");
    type Prepared = RecordingKit;
    type Expected = ();
    type Output<'a> = &'a RecordingKit;
    fn prepare(
        _: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: kit,
            expected: (),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
    }
    fn verify<'a>((): &(), actual: Self::Output<'a>, checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let entry = actual.enter("verifier.read".into());
        actual.leave(entry, &[]);
        checks.check("output", Ok(()));
    }
}

#[test]
fn verifier_cannot_supply_evidence_for_an_empty_measured_operation() {
    let manifest =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point/case.toml");
    let mut output = Vec::new();
    let mut suite = Suite::from_args(["--case", "verifier-only", "--samples", "1"], &mut output)
        .expect("parse selected case");
    suite
        .run::<VerifierOnly>(&manifest)
        .expect("run to completion");
    assert!(suite.finish().is_err());
    let output = String::from_utf8(output).expect("text report");
    assert!(output.contains("FAIL\tverifier-only\tcomponent-entry"));
    assert!(output.contains("FAIL\tverifier-only\tpoint.verifier.read.present"));
}

#[test]
fn one_selector_cannot_register_different_case_types() {
    struct AnotherRead;

    impl ReplayCase<RecordingKit> for AnotherRead {
        const OPERATION: OperationId = Read::OPERATION;
        type Prepared = ();
        type Expected = ();
        type Output<'a> = ();

        fn prepare(
            capture: &Capture,
            kit: RecordingKit,
        ) -> Result<Preparation<(), ()>, ReplayError> {
            Read::prepare(capture, kit)
        }

        fn run(state: &mut ()) {
            Read::run(state);
        }

        fn verify<'a>(expected: &(), actual: (), checks: &mut crate::OracleChecks)
        where
            Self::Prepared: 'a,
        {
            Read::verify(expected, actual, checks);
        }
    }

    let mut output = Vec::new();
    let mut suite = Suite::from_args(["--list"], &mut output).expect("valid list mode");
    suite.run::<Read>("first").expect("first capture");
    suite
        .run_corpus_matrix::<Read>("more")
        .expect("same case across corpora");
    let error = suite
        .run_corpus_matrix::<AnotherRead>("other")
        .expect_err("ambiguous selector");
    assert!(
        error
            .to_string()
            .contains("multiple replay implementations registered for sample")
    );
}

#[test]
fn sibling_with_the_same_counts_cannot_claim_the_enclosing_clock() {
    let capture = Capture::load(&Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point"),
    ))
    .expect("nested capture");
    let operation = OperationId::new("nested-entry");
    let kit = RecordingKit::default();
    let outer = kit.enter("component.outer".into());
    let inner = kit.enter("component.inner".into());
    kit.leave(inner, &[]);
    kit.leave(outer, &[]);
    kit.verify_points(&capture, operation)
        .expect("one enclosing production span");

    let sibling = RecordingKit::default();
    let first = sibling.enter("component.outer".into());
    sibling.leave(first, &[]);
    let second = sibling.enter("component.inner".into());
    sibling.leave(second, &[]);
    let error = sibling
        .verify_points(&capture, operation)
        .expect_err("identical point counts cannot turn siblings into one call");
    assert!(error.to_string().contains("component-clock"));
}

#[test]
fn a_workflow_point_cannot_claim_a_component_dispatch() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("workflow capture");
    let operation = OperationId::new("sample");
    assert!(
        !capture
            .reference()
            .components
            .contains_key(<&str>::from(operation))
    );
    let point = PointName::from("sample.point");
    let counts = [
        instrumentation::MeasurementCount {
            name: "files_scanned".into(),
            value: 17.into(),
        },
        instrumentation::MeasurementCount {
            name: "files_skipped".into(),
            value: 3.into(),
        },
    ];
    let kit = RecordingKit::default();
    kit.begin_sample();
    kit.measure_with_counts(point, &counts, || ());
    kit.verify_points(&capture, operation)
        .expect("ordinary workflow point");
    kit.begin_sample();
    kit.at_point("sample.point")
        .measure_component(point, &counts, || ());
    let error = kit
        .verify_points(&capture, operation)
        .expect_err("a matching point does not prove production component entry");
    assert!(
        error
            .to_string()
            .contains("requires a declared production source"),
        "{error}"
    );
    assert!(error.to_string().contains("component-dispatch-count"));
}

#[test]
fn lending_replay_rejects_an_inflated_operation_count_even_when_points_match() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("load before recording");
    let recorder = RecordingKit::default();
    let component = recorder.component();
    recorder.begin_sample();
    component.measure("component.read".into(), || ());
    recorder
        .verify_points(&capture, OperationId::new("component-read"))
        .expect("a single dispatch agrees with one declared operation");
    let error = recorder
        .verify_points(&capture, OperationId::new("miscounted-dispatch"))
        .expect_err("the same single dispatch cannot count as two operations");
    assert!(error.to_string().contains("component-dispatch-count"));
}

#[test]
fn a_single_production_point_cannot_be_priced_as_two_operations() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("captured reader");
    let kit = RecordingKit::default();
    let start = kit.enter("component.read".into());
    kit.leave(start, &[]);
    kit.verify_points(&capture, OperationId::new("component-read"))
        .expect("one measured point");
    let error = kit
        .verify_points(&capture, OperationId::new("miscounted-dispatch"))
        .expect_err("a single point cannot price two operations");
    assert!(error.to_string().contains("component-dispatch-count"));
}

#[test]
fn an_enclosing_production_clock_cannot_be_priced_as_two_operations() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("captured reader");
    let kit = RecordingKit::default();
    let outer = kit.enter("component.outer".into());
    let inner = kit.enter("component.inner".into());
    kit.leave(inner, &[]);
    kit.leave(outer, &[]);
    kit.verify_points(&capture, OperationId::new("nested-entry"))
        .expect("one measured operation with a child");
    let error = kit
        .verify_points(&capture, OperationId::new("miscounted-entry"))
        .expect_err("an enclosing point cannot price two operations");
    assert!(error.to_string().contains("component-dispatch-count"));
}

#[test]
fn batch_replay_preserves_two_independent_production_calls() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("captured reader");
    let kit = RecordingKit::default();
    for _ in 0_usize..2_usize {
        let start = kit.enter("component.read".into());
        kit.leave(start, &[]);
    }
    kit.verify_points(&capture, OperationId::new("reader-batch"))
        .expect("each call in the batch ran");
}

struct BoundRead;
struct Reader<const ID: u8>(RecordingKit);

impl<const ID: u8> ReplayCase<RecordingKit, Reader<ID>> for BoundRead {
    const OPERATION: OperationId = OperationId::new("sample.outcomes");
    type Prepared = Reader<ID>;
    type Expected = u64;
    type Output<'a> = u64;

    fn prepare(
        capture: &Capture,
        kit: Reader<ID>,
    ) -> Result<Preparation<Self::Prepared, u64>, ReplayError> {
        Ok(Preparation {
            prepared: kit,
            expected: capture.operation_count(OperationId::new("sample.outcomes"))?,
        })
    }

    fn run(state: &mut Self::Prepared) -> u64 {
        state.0.outcome("sample.point".into(), "complete".into());
        1
    }

    fn verify<'a>(expected: &u64, actual: u64, checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "completion",
            if *expected == actual {
                Ok(())
            } else {
                Err(ReplayError::new("wrong count"))
            },
        );
    }
}

#[test]
fn binding_runs_once_per_sample_and_again_for_the_independent_audit() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point/case.toml");
    for args in [vec!["--samples", "2"], vec!["--audit"]] {
        let calls = std::cell::Cell::new(0_usize);
        let mut output = Vec::new();
        let mut suite = Suite::from_args(args, &mut output).expect("runner options");
        suite
            .run_with::<BoundRead, _>(&path, |kit| {
                calls.set(calls.get() + 1);
                // Setup observations must disappear before the operation starts.
                kit.outcome("sample.point".into(), "setup".into());
                Reader::<1>(kit)
            })
            .expect("execute bound reader");
        let passed = suite.finish().is_ok();
        assert!(passed, "{}", String::from_utf8_lossy(&output));
        assert_eq!(calls.get(), 2);
    }
}

#[test]
fn detached_service_cannot_supply_recording_evidence_even_on_the_audit_rerun() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point/case.toml");
    for detach_at in [1_usize, 2] {
        let calls = std::cell::Cell::new(0_usize);
        let mut output = Vec::new();
        let mut suite = Suite::from_args(["--audit"], &mut output).expect("audit");
        suite
            .run_with::<BoundRead, _>(&path, |kit| {
                calls.set(calls.get() + 1);
                Reader::<1>(if calls.get() == detach_at {
                    RecordingKit::default()
                } else {
                    kit
                })
            })
            .expect("write transcript");
        assert!(suite.finish().is_err());
        assert_eq!(calls.get(), detach_at);
        let report = str::from_utf8(&output).expect("transcript");
        assert!(report.contains("FAIL\tsample.outcomes"), "{report}");
        assert_eq!(
            report.contains("FAIL\tsample.outcomes\taudit.wrong-answer"),
            detach_at == 2
        );
    }
}

#[test]
fn listing_and_filtering_skip_binding_and_registration_tracks_the_input_type() {
    let mut output = Vec::new();
    let mut list = Suite::from_args(["--list"], &mut output).expect("list");
    list.run_corpus_matrix_with::<BoundRead, Reader<1>>("absent", |_| panic!("list bound"))
        .expect("discovery must be lazy");
    let error = list
        .run_with::<BoundRead, Reader<2>>("absent", |_| panic!("duplicate bound"))
        .expect_err("a second input must not replace the first");
    assert!(
        error
            .to_string()
            .contains("multiple replay implementations")
    );
    list.finish().expect("matched");
    assert_eq!(output, b"sample.outcomes\n");
    let mut selected = Suite::from_args(["--case", "other"], std::io::sink()).expect("filter");
    selected
        .run_with::<BoundRead, Reader<1>>("absent", |_| panic!("unselected bound"))
        .expect("skip unrelated case");
    assert!(selected.finish().is_err());
}

#[test]
fn binding_failure_is_reported_before_sampling() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point/case.toml");
    let mut output = Vec::new();
    let mut suite = Suite::from_args(["--samples", "1"], &mut output).expect("sample");
    suite
        .run_with::<BoundRead, Reader<1>>(path, |_| panic!("fixture unavailable"))
        .expect("write preparation failure");
    assert!(suite.finish().is_err());
    let report = str::from_utf8(&output).expect("text");
    assert!(
        report.contains("FAIL\tsample.outcomes\tprepare"),
        "{report}"
    );
    assert!(!report.contains("REPLAY\t"), "{report}");
}

#[cfg(feature = "paired-inputs")]
thread_local! {
    static NAMED_RUNS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(feature = "paired-inputs")]
#[divan::bench(args = ["named"])]
fn named_variant(bencher: divan::Bencher<'_, '_>, name: &str) {
    NAMED_RUNS.set(NAMED_RUNS.get() + 1_u32);
    bencher.bench_local(|| std::hint::black_box(name));
}

#[cfg(feature = "paired-inputs")]
#[test]
fn named_argument_runs_only_as_a_variant() {
    NAMED_RUNS.set(0);
    crate::benches::worker::paired_benches().test_benches();
    assert_eq!(NAMED_RUNS.get(), 0);
    crate::benches::worker::variant_benches().test_benches();
    assert_eq!(NAMED_RUNS.get(), 1);
}

#[test]
fn selected_batch_uses_only_the_disjoint_production_clocks_and_checks_dispatches() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("captured reader");
    let kit = RecordingKit::default();
    let component = kit.at_batch_point("component.read");
    component.measure("component.read".into(), || ());
    kit.begin_sample();
    component.measure("workflow".into(), || {
        component.measure_leaf("component.read".into(), || ());
        component.measure_component("component.read".into(), &[], || ());
    });
    let id = OperationId::new("selected-batch");
    kit.verify_points(&capture, id)
        .expect("two independent reads");
    let observed = kit.observations().expect("valid selection");
    let elapsed = observed
        .measured_component(&capture, id)
        .expect("selected clock");
    assert_eq!(observed.points.len(), 1);
    let point = observed.points.values().next().expect("reader");
    assert_eq!((elapsed.wall, elapsed.cpu), (point.wall, point.cpu));
    let error = kit
        .verify_points(&capture, OperationId::new("extra-calls"))
        .expect_err("two recorded reads cannot be charged to one operation");
    assert!(error.to_string().contains("component-dispatch-count"));
    kit.begin_sample();
    assert!(kit.verify_points(&capture, id).is_err());
    component.measure("component.read".into(), || ());
    assert!(kit.verify_points(&capture, id).is_err());
}

#[test]
fn batches_reject_recursive_calls_mixed_points_and_single_dispatch_kits() {
    let kit = RecordingKit::default();
    let point = PointName::from("component.read");
    let selected = kit.at_batch_point("component.read");
    selected.measure(point, || selected.measure(point, || ()));
    assert!(kit.observations().is_err());
    kit.begin_sample();
    selected.measure(point, || ());
    kit.measure("outside".into(), || ());
    assert!(kit.observations().is_err());
    kit.begin_sample();
    let single = kit.at_point("component.read");
    single.measure(point, || ());
    assert!(kit.observations().is_err());
    let original = RecordingKit::default();
    let one = original.at_point("component.read");
    one.measure(point, || ());
    one.measure(point, || ());
    assert!(original.observations().is_err());
}

#[test]
fn batch_selection_survives_sample_reset_and_rejects_overlap_across_threads() {
    let kit = RecordingKit::default();
    let point = PointName::from("component.read");
    let selected = kit.at_batch_point("component.read");
    let start = selected.enter(point);
    std::thread::scope(|scope| {
        let child = scope.spawn(|| selected.measure(point, || ()));
        child.join().expect("second thread finished");
    });
    selected.leave(start, &[]);
    assert!(kit.observations().is_err());
    let other = kit.at_batch_point("component.other");
    kit.begin_sample();
    other.measure("component.other".into(), || ());
    assert!(kit.observations().is_err());
}

#[test]
fn unselected_outer_work_cannot_supply_a_required_batch_clock() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture = Capture::load(&Capture::manifest(&directory)).expect("captured reader");
    let kit = RecordingKit::default();
    for _ in 0_usize..2_usize {
        kit.measure("component.read".into(), || ());
    }
    let error = kit
        .verify_points(&capture, OperationId::new("selected-batch"))
        .expect_err("a workflow clock cannot replace a batch clock");
    assert!(error.to_string().contains("component-batch-clock"));
}
