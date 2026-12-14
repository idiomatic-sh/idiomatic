use super::collector;
use std::hint::black_box;
use std::time::Duration;

#[test]
fn a_busy_interval_accumulates_wall_and_thread_cpu_time() {
    let start = collector::start();
    let mut checksum = 0_u64;
    for value in 0..100_000 {
        checksum = black_box(checksum.rotate_left(7) ^ value);
    }
    assert_ne!(checksum, 0);
    let elapsed = collector::elapsed(&start);
    assert!(elapsed.wall > Duration::ZERO);
    assert!(elapsed.cpu > Duration::ZERO);
}

#[test]
fn a_lending_replay_requires_exactly_one_dispatch_and_prices_its_body() {
    use instrumentation::Instruments as _;
    let recorder = crate::RecordingKit::default();
    let kit = recorder.component();
    recorder.begin_sample();
    let parse = kit.enter("parse".into());
    kit.leave(parse, &[]);
    assert!(
        recorder.observations().is_err(),
        "a parse cannot stand in for a fill"
    );

    kit.measure("fill".into(), || {
        let nested = kit.enter("nested".into());
        kit.leave(nested, &[]);
    });
    let decoded = kit.enter("decode".into());
    kit.leave(decoded, &[]);
    let one = recorder.observations().expect("one completed operation");
    assert_eq!(one.points.len(), 2);
    let fill = one
        .points
        .iter()
        .find(|(point, _)| point.0.as_ref() == "fill")
        .expect("the actual component was recorded")
        .1;
    let elapsed = one
        .component_elapsed
        .expect("the call supplies its own clocks");
    assert_eq!(elapsed.wall, fill.wall);
    assert_eq!(elapsed.cpu, fill.cpu);
    kit.measure("second".into(), || ());
    assert!(
        recorder.observations().is_err(),
        "a parent running two fills cannot act as an independent replay"
    );
}

#[test]
fn a_native_conformance_target_preserves_its_default_and_accepts_replay_options() {
    assert!(!crate::selected_from_args(["--nocapture"]));
    assert!(crate::selected_from_args(["--case", "leaf"]));
    assert!(crate::selected_from_args(["--bmf"]));
}

#[test]
fn nextest_lists_conformance_once_and_never_consumes_replay_listing() {
    let mut listing = Vec::new();
    assert!(crate::list_conformance(["--list", "--format", "terse"], &mut listing).unwrap());
    assert_eq!(listing, b"conformance: test\n");
    listing.clear();
    assert!(
        crate::list_conformance(["--list", "--format", "terse", "--ignored"], &mut listing)
            .unwrap()
    );
    for args in [
        &["--list"][..],
        &["--list", "--case", "leaf"],
        &["--list", "--format", "terse", "--case", "leaf"],
        &["--exact", "conformance"],
    ] {
        assert!(!crate::list_conformance(args, &mut listing).unwrap());
    }
    assert_eq!(listing, b"");
    assert!(crate::selected_from_args(["--list"]));
    assert!(!crate::selected_from_args(["--exact", "conformance"]));
}

#[test]
fn point_probe_requires_one_call_to_the_full_worker_point() {
    use instrumentation::Instruments as _;
    let probe = crate::PointProbe::new("provider.read");
    let worker = probe.worker();
    let storage = probe.storage();
    for (worker_calls, storage_calls) in [(0_u64, 0_u64), (2, 0), (0, 1), (1, 1)] {
        let error = probe
            .verify_once(|| {
                for _ in 0..worker_calls {
                    worker.measure("provider.read".into(), || ());
                }
                for _ in 0..storage_calls {
                    storage.measure("provider.read".into(), || ());
                }
            })
            .expect_err("only one worker call and zero storage calls can pass");
        assert!(error.to_string().contains("provider.read"));
        assert!(error.to_string().contains(&format!(
            "observed worker={worker_calls} storage={storage_calls}"
        )));
    }
    assert!(
        probe
            .verify_once(|| worker.measure("other.read".into(), || ()))
            .is_err()
    );
}

#[test]
fn point_probe_preserves_output_and_allows_other_completed_points() {
    use instrumentation::Instruments as _;
    let probe = crate::PointProbe::new("provider.read");
    let output = probe
        .verify_once(|| {
            probe.worker().measure("provider.visit".into(), || {
                probe.worker().measure("provider.read".into(), || {
                    probe
                        .storage()
                        .measure("store.lookup".into(), || String::from("value"))
                })
            })
        })
        .expect("only the worker received the selected point");
    assert_eq!(output, "value");
}

#[test]
fn point_probe_resets_both_recorders_for_each_operation() {
    use instrumentation::Instruments as _;
    let probe = crate::PointProbe::new("provider.read");
    let worker = probe.worker();
    let read = || worker.measure("provider.read".into(), || ());
    read();
    probe.storage().measure("provider.read".into(), || ());
    probe.verify_once(read).expect("setup calls are excluded");
    probe.verify_once(read).expect("prior calls are excluded");
    assert!(probe.verify_once(|| ()).is_err());
}

#[test]
fn point_probe_rejects_unfinished_spans_on_either_recorder() {
    use instrumentation::Instruments as _;
    let probe = crate::PointProbe::new("provider.read");
    for (role, kit) in [("worker", probe.worker()), ("storage", probe.storage())] {
        let error = probe
            .verify_once(|| {
                probe.worker().measure("provider.read".into(), || ());
                kit.enter("unrelated".into())
            })
            .expect_err("every span must finish");
        assert!(error.to_string().contains(role));
    }
}
