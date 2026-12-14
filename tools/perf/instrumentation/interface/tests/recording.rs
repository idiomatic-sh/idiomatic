//! Verify the public recorder contract using a scanner's own points and units.
#![cfg(feature = "recording")]

use instrumentation::{
    Instruments, MeasurementCount, PointName, count_literal, outcome_literal, point_literal,
    recording::{Recorder, RecordingError},
};
use std::{collections::BTreeMap, thread};

const WALK: PointName = point_literal(b"scan.walk");
const FILE: PointName = point_literal(b"scan.file");

fn scanned(amount: u64) -> MeasurementCount {
    MeasurementCount {
        name: count_literal(b"files_scanned"),
        value: amount.into(),
    }
}

fn skipped(amount: u64) -> MeasurementCount {
    MeasurementCount {
        name: count_literal(b"files_skipped"),
        value: amount.into(),
    }
}

#[test]
fn named_zero_is_present_and_empty_counts_are_absent() {
    let kit = Recorder::default();
    let outer = kit.enter(WALK);
    kit.leave(kit.enter(FILE), &[]);
    kit.leave(outer, &[skipped(0), scanned(3)]);
    kit.leave(kit.enter(WALK), &[scanned(2), skipped(0)]);
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&thread::current().id()].points;
    assert_eq!(points["scan.walk"].calls, 2);
    assert_eq!(points["scan.file"].calls, 1);
    assert_eq!(points["scan.file"].counts, BTreeMap::new());
    let expected = BTreeMap::from([("files_scanned", 5), ("files_skipped", 0)]);
    let actual = &points["scan.walk"].counts;
    assert_eq!(actual, &expected);
    // The independent map checks names and totals, including an omitted zero, extra zero and exchanged units.
    assert_ne!(actual, &BTreeMap::from([("files_scanned", 5)]));
    assert_ne!(
        actual,
        &BTreeMap::from([
            ("files_scanned", 5),
            ("files_skipped", 0),
            ("files_cached", 0)
        ])
    );
    assert_ne!(
        actual,
        &BTreeMap::from([("files_scanned", 0), ("files_skipped", 5)])
    );
}

#[test]
fn threads_keep_independent_point_and_outcome_totals() {
    let kit = Recorder::default();
    let ids = [2, 3]
        .map(|amount| {
            let worker = kit.clone();
            thread::spawn(move || {
                let start = worker.enter(FILE);
                worker.outcome(FILE, outcome_literal(b"read"));
                worker.leave(start, &[scanned(amount)]);
                thread::current().id()
            })
        })
        .map(|handle| handle.join().unwrap());
    let snapshot = kit.snapshot().unwrap();
    assert_eq!(snapshot.threads.len(), 2);
    for (id, amount) in ids.into_iter().zip([2, 3]) {
        let point = &snapshot.threads[&id].points["scan.file"];
        assert_eq!(point.calls, 1);
        assert_eq!(point.counts, BTreeMap::from([("files_scanned", amount)]));
        assert_eq!(point.outcomes, BTreeMap::from([("read", 1)]));
    }
}

#[test]
fn duplicate_invalidates_the_recording_including_future_reads() {
    let kit = Recorder::default();
    kit.leave(kit.enter(FILE), &[scanned(7), scanned(0)]);
    let expected = Err(RecordingError::DuplicateCount {
        point: "scan.file",
        count: "files_scanned",
    });
    assert_eq!(kit.snapshot(), expected);
    let outer = kit.enter(WALK);
    let inner = kit.enter(FILE);
    kit.leave(outer, &[]);
    kit.leave(inner, &[]);
    kit.outcome(FILE, outcome_literal(b"after_error"));
    assert_eq!(kit.snapshot(), expected);
}

#[test]
fn a_full_width_count_can_accumulate_zero_but_cannot_wrap() {
    let kit = Recorder::default();
    kit.leave(kit.enter(FILE), &[scanned(u64::MAX)]);
    kit.leave(kit.enter(FILE), &[scanned(0)]);
    let previous = kit.snapshot().unwrap();
    kit.leave(kit.enter(FILE), &[scanned(1)]);
    assert_eq!(
        kit.snapshot(),
        Err(RecordingError::CountOverflow {
            point: "scan.file",
            count: "files_scanned"
        })
    );
    assert_eq!(
        previous.threads[&thread::current().id()].points["scan.file"].counts["files_scanned"],
        u64::MAX
    );
}

#[test]
fn a_snapshot_requires_all_spans_to_close_in_order() {
    let kit = Recorder::default();
    let open = kit.enter(FILE);
    assert_eq!(kit.snapshot(), Err(RecordingError::OpenSpans));
    kit.leave(open, &[]);
    kit.snapshot().unwrap();
    let outer = kit.enter(FILE);
    let inner = kit.enter(FILE);
    kit.leave(outer, &[]);
    kit.leave(inner, &[]);
    assert_eq!(kit.snapshot(), Err(RecordingError::OutOfOrder));
}

#[test]
fn a_span_cannot_move_to_another_worker_or_recorder() {
    let kit = Recorder::default();
    let start = kit.enter(FILE);
    let clone = kit.clone();
    thread::spawn(move || clone.leave(start, &[]))
        .join()
        .unwrap();
    assert_eq!(kit.snapshot(), Err(RecordingError::WrongThread));
    let producer = Recorder::default();
    let other = Recorder::default();
    other.leave(producer.enter(FILE), &[]);
    assert_eq!(other.snapshot(), Err(RecordingError::WrongRecorder));
    assert_eq!(producer.snapshot(), Err(RecordingError::OpenSpans));
}

#[test]
fn a_joined_worker_that_abandoned_its_span_cannot_produce_complete_totals() {
    let kit = Recorder::default();
    let worker = kit.clone();
    thread::spawn(move || drop(worker.enter(FILE)))
        .join()
        .unwrap();
    assert_eq!(kit.snapshot(), Err(RecordingError::OpenSpans));
    kit.leave(kit.enter(WALK), &[]);
    assert_eq!(kit.snapshot(), Err(RecordingError::OpenSpans));
}

#[test]
fn an_outcome_can_be_recorded_without_a_span() {
    let kit = Recorder::default();
    kit.outcome(FILE, outcome_literal(b"skipped"));
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&thread::current().id()].points["scan.file"];
    assert_eq!(point.calls, 0);
    assert!(point.counts.is_empty());
    assert_eq!(point.outcomes, BTreeMap::from([("skipped", 1)]));
}

#[test]
fn fallible_calls_record_one_outcome_and_keep_their_results() {
    let kit = Recorder::default();
    for result in [Ok(17), Err("unread")] {
        assert_eq!(kit.measure_result(FILE, || result), result);
    }
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&thread::current().id()].points["scan.file"];
    assert_eq!(point.calls, 2);
    assert_eq!(
        point.outcomes,
        BTreeMap::from([("Succeeded", 1), ("Failed", 1)])
    );
}

#[test]
fn nested_guards_close_in_reverse_order_during_unwind() {
    let kit = Recorder::default();
    let result = std::panic::catch_unwind(|| {
        let _walk = kit.span(WALK);
        let _file = kit.span(FILE);
        panic!("interrupted scan");
    });
    assert!(result.is_err());
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&thread::current().id()].points;
    for name in ["scan.walk", "scan.file"] {
        assert_eq!(points[name].calls, 1);
        assert!(points[name].counts.is_empty());
        assert!(points[name].outcomes.is_empty());
    }
}

#[test]
fn dropping_an_outer_guard_first_invalidates_the_recording() {
    let kit = Recorder::default();
    let walk = kit.span(WALK);
    let file = kit.span(FILE);
    drop(walk);
    drop(file);
    assert_eq!(kit.snapshot(), Err(RecordingError::OutOfOrder));
}
