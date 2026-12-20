use super::collector;
use instrumentation::Instruments as _;
use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn a_busy_interval_accumulates_wall_and_thread_cpu_time() {
    let deadline = Instant::now() + Duration::from_secs(1);
    let start = collector::start();
    // A short batch can fit entirely between Windows thread CPU clock ticks.
    let elapsed = loop {
        let mut checksum = 0_u64;
        for value in 0..100_000 {
            checksum = black_box(checksum.rotate_left(7) ^ value);
        }
        assert_ne!(checksum, 0);
        let sample = collector::elapsed(&start);
        if sample.cpu > Duration::ZERO
            || sample.wall >= Duration::from_secs(1)
            || Instant::now() >= deadline
        {
            break sample;
        }
    };
    assert!(elapsed.wall > Duration::ZERO);
    assert!(elapsed.cpu > Duration::ZERO);
}

#[test]
fn a_lending_replay_requires_exactly_one_dispatch_and_prices_its_body() {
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
fn point_probe_requires_each_selected_worker_pull_and_preserves_the_answer() {
    let probe = crate::PointProbe::new("provider.pull");
    let worker = probe.worker();
    let storage = probe.storage();
    let pull = || worker.measure("provider.pull".into(), || 7_u8);
    for _ in 0_u8..2 {
        let values = probe
            .verify_calls(2, || [pull(), pull()])
            .expect("two worker pulls");
        assert_eq!(values, [7, 7]);
    }
    let zero = probe
        .verify_calls(0, || ())
        .expect_err("zero cannot prove a pull");
    assert!(zero.to_string().contains("positive"));
    for (own, other, stored) in [
        (1_u64, 0_u64, 0_u64),
        (3, 0, 0),
        (1, 1, 0),
        (2, 0, 1),
        (1, 0, 1),
    ] {
        let error = probe
            .verify_calls(2, || {
                for _ in 0..own {
                    worker.measure("provider.pull".into(), || ());
                }
                for _ in 0..other {
                    worker.measure("other.pull".into(), || ());
                }
                for _ in 0..stored {
                    storage.measure("provider.pull".into(), || ());
                }
            })
            .expect_err("two selected worker pulls and no storage pull are required");
        assert!(error.to_string().contains(&format!("provider.pull expected worker=2 storage=0 calls, observed worker={own} storage={stored}")));
    }
}

#[test]
fn point_probe_preserves_output_and_allows_other_completed_points() {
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

/// Independent test counts for the second of three declared keys.
fn key_counts() -> [instrumentation::MeasurementCount; 2] {
    [
        instrumentation::MeasurementCount {
            name: "key_count".into(),
            value: 3_u64.into(),
        },
        instrumentation::MeasurementCount {
            name: "key_ordinal".into(),
            value: 2_u64.into(),
        },
    ]
}

#[test]
fn key_slot_requires_an_existing_one_based_position() {
    for (ordinal, count) in [(0, 0), (1, 0), (0, 3), (4, 3)] {
        let error = crate::KeySlot::new(ordinal, count).expect_err("no such declared key");
        assert!(error.to_string().contains("outside"));
    }
    for (ordinal, count) in [(1, 1), (1, 3), (3, 3)] {
        let _slot = crate::KeySlot::new(ordinal, count).expect("valid declared key");
    }
}

#[test]
fn keyed_probe_requires_a_whole_fill_name_before_dispatch() {
    for name in ["provider.read", "provider.fill_key", "provider.fill.extra"] {
        let probe = crate::PointProbe::new(name);
        let slot = crate::KeySlot::new(2, 3).unwrap();
        let mut called = false;
        assert!(probe.verify_keyed_once(slot, || called = true).is_err());
        assert!(!called);
    }
}

#[test]
fn keyed_probe_resets_recordings_and_preserves_output_with_other_calls() {
    let probe = crate::PointProbe::new("provider.fill");
    let slot = crate::KeySlot::new(2, 3).unwrap();
    let worker = probe.worker();
    let storage = probe.storage();
    worker.measure("provider.fill".into(), || ());
    storage.measure("provider.fill_key".into(), || ());
    for value in ["first", "second"] {
        let output = probe
            .verify_keyed_once(slot, || {
                worker.measure("visit".into(), || {
                    worker.measure_component("provider.fill_key".into(), &key_counts(), || {
                        storage.measure("other.fill".into(), || value.to_owned())
                    })
                })
            })
            .unwrap();
        assert_eq!(output, value);
    }
}

#[test]
fn keyed_probe_requires_one_paired_call_on_the_worker_only() {
    let probe = crate::PointProbe::new("provider.fill");
    let slot = crate::KeySlot::new(2, 3).unwrap();
    for (workers, stores) in [(0_u64, 0_u64), (2, 0), (0, 1), (1, 1)] {
        let error = probe
            .verify_keyed_once(slot, || {
                probe
                    .worker()
                    .measure_component("other.fill_key".into(), &key_counts(), || ());
                for (kit, calls) in [(probe.worker(), workers), (probe.storage(), stores)] {
                    for _ in 0..calls {
                        kit.measure_component("provider.fill_key".into(), &key_counts(), || ());
                    }
                }
            })
            .unwrap_err();
        assert!(error.to_string().contains("provider.fill_key"));
        assert!(
            error
                .to_string()
                .contains(&format!("observed worker={workers} storage={stores}"))
        );
    }
}

#[test]
fn keyed_probe_rejects_whole_fills_and_unfinished_scopes_on_either_recorder() {
    let probe = crate::PointProbe::new("provider.fill");
    let slot = crate::KeySlot::new(2, 3).unwrap();
    let keyed = || {
        probe
            .worker()
            .measure_component("provider.fill_key".into(), &key_counts(), || ());
    };
    for (role, kit) in [("worker", probe.worker()), ("storage", probe.storage())] {
        let whole = probe
            .verify_keyed_once(slot, || {
                keyed();
                kit.measure("provider.fill".into(), || ());
            })
            .unwrap_err();
        assert!(whole.to_string().contains(role));
        let unfinished = probe
            .verify_keyed_once(slot, || {
                keyed();
                kit.enter("other".into())
            })
            .unwrap_err();
        assert!(unfinished.to_string().contains(role));
    }
    assert!(
        probe
            .verify_keyed_once(slot, || {
                keyed();
                probe
                    .storage()
                    .outcome("provider.fill_key".into(), "reported".into());
            })
            .is_err()
    );
}

#[test]
fn keyed_probe_checks_exactly_the_declared_counters_on_the_paired_point() {
    let probe = crate::PointProbe::new("provider.fill");
    let slot = crate::KeySlot::new(2, 3).unwrap();
    let [count, ordinal] = key_counts();
    let extra = instrumentation::MeasurementCount {
        name: "extra".into(),
        value: 1_u64.into(),
    };
    for counts in [
        &[][..],
        &[count],
        &[ordinal],
        &[count, ordinal, extra],
        &[count, count, ordinal],
        &[
            instrumentation::MeasurementCount {
                value: 4_u64.into(),
                ..count
            },
            ordinal,
        ],
        &[
            count,
            instrumentation::MeasurementCount {
                value: 1_u64.into(),
                ..ordinal
            },
        ],
    ] {
        let error = probe
            .verify_keyed_once(slot, || {
                let worker = probe.worker();
                worker.measure_component("other.fill_key".into(), &key_counts(), || ());
                worker.measure_component("provider.fill_key".into(), counts, || ());
            })
            .unwrap_err();
        assert!(error.to_string().contains("provider.fill_key"));
    }
}

#[test]
fn selected_pulls_keep_the_production_source_and_reject_an_unrelated_file() {
    let recorder = crate::RecordingKit::default();
    let kit = recorder.at_batch_point("reader.pull");
    recorder.begin_sample();
    let rows = kit.measure_pulls("reader.pull".into(), 0_u8..2);
    assert_eq!(rows.collect::<Vec<_>>(), [0, 1]);
    let observed = recorder.observations().expect("balanced pulls");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    observed
        .verify_source(&src.join("collector_test.rs"))
        .expect("producer");
    let error = observed
        .verify_source(&src.join("recording.rs"))
        .expect_err("the recording helper is not the producer");
    assert!(
        error
            .to_string()
            .contains("expected first production entry")
    );
}
