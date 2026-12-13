//! Deterministic ownership, accounting and malformed observation tests.
use super::timing::{Clock, NativeClock, Reading, TimedRecorder};
use instrumentation::{
    Instruments as _, MeasurementCount, count_literal, outcome_literal, point_literal,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Manual(Arc<Mutex<Reading>>);

impl Manual {
    fn set(&self, wall_ns: u128, cpu_ns: u128) {
        *self.0.lock().expect("clock") = Reading { wall_ns, cpu_ns };
    }
}
impl Clock for Manual {
    fn read(&self) -> Option<Reading> {
        Some(*self.0.lock().expect("clock"))
    }
}

#[test]
fn nested_work_and_recursion_reconcile_without_charging_a_parent_twice() {
    let clock = Manual::default();
    let kit = TimedRecorder::new(clock.clone());
    let outer = kit.enter(point_literal(b"outer"));
    clock.set(4, 2);
    let inner = kit.enter(point_literal(b"inner"));
    clock.set(8, 5);
    let nested = kit.enter(point_literal(b"inner"));
    clock.set(11, 6);
    kit.leave(nested, &[]);
    clock.set(12, 7);
    kit.leave(
        inner,
        &[MeasurementCount {
            name: count_literal(b"rows"),
            value: 3.into(),
        }],
    );
    clock.set(17, 9);
    kit.outcome(point_literal(b"outer"), outcome_literal(b"ok"));
    clock.set(20, 11);
    kit.leave(outer, &[]);
    let workers = kit.snapshot().expect("complete profile");
    let [worker] = workers.as_slice() else {
        panic!("one worker")
    };
    let outer_point = worker.points.get("outer").expect("outer");
    let inner_point = worker.points.get("inner").expect("inner");
    assert_eq!(outer_point.calls, 1);
    assert_eq!(outer_point.outcomes.get("ok"), Some(&1));
    assert_eq!(
        outer_point.time.inclusive,
        Reading {
            wall_ns: 20,
            cpu_ns: 11
        }
    );
    assert_eq!(
        outer_point.time.own,
        Reading {
            wall_ns: 12,
            cpu_ns: 6
        }
    );
    assert_eq!(inner_point.calls, 2);
    assert_eq!(
        inner_point.time.inclusive,
        Reading {
            wall_ns: 11,
            cpu_ns: 6
        }
    );
    assert_eq!(
        inner_point.time.own,
        Reading {
            wall_ns: 8,
            cpu_ns: 5
        }
    );
    assert_eq!(inner_point.counts.get("rows"), Some(&3));
}

#[test]
fn workers_share_a_recorder_but_never_subtract_each_others_intervals() {
    let kit = TimedRecorder::new(NativeClock::default());
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for _ in 0_usize..2_usize {
            let _worker = scope.spawn(|| kit.measure(point_literal(b"same"), || barrier.wait()));
        }
    });
    let workers = kit.snapshot().expect("joined threads");
    assert_eq!(workers.len(), 2);
    for worker in workers {
        let point = worker.points.get("same").expect("worker observation");
        assert_eq!(point.time.own, point.time.inclusive);
        assert_eq!(point.calls, 1);
    }
}

#[test]
fn switching_recorders_on_one_worker_does_not_mix_results() {
    let first = TimedRecorder::new(Manual::default());
    let second = TimedRecorder::new(Manual::default());
    let start = first.enter(point_literal(b"first"));
    second.measure(point_literal(b"second"), || ());
    first.leave(start, &[]);
    for (kit, expected) in [(first, "first"), (second, "second")] {
        let workers = kit.snapshot().expect("complete profile");
        let worker = workers.first().expect("one worker");
        assert_eq!(worker.points.len(), 1);
        assert!(worker.points.contains_key(expected));
    }
}

#[test]
fn an_unfinished_or_misrouted_span_invalidates_the_profile() {
    let first = TimedRecorder::new(Manual::default());
    let second = TimedRecorder::new(Manual::default());
    let start = first.enter(point_literal(b"open"));
    let _open = first.snapshot().expect_err("invalid observation must fail");
    second.leave(start, &[]);
    let _unclosed = first.snapshot().expect_err("invalid observation must fail");
    let _foreign = second
        .snapshot()
        .expect_err("invalid observation must fail");
}

#[test]
fn clock_regression_and_invalid_nesting_are_rejected() {
    let clock = Manual::default();
    clock.set(10, 9);
    let bad_clock = TimedRecorder::new(clock.clone());
    bad_clock.measure(point_literal(b"bad"), || clock.set(9, 8));
    let _error = bad_clock
        .snapshot()
        .expect_err("invalid observation must fail");
    let wrong_order = TimedRecorder::new(clock);
    let outer = wrong_order.enter(point_literal(b"outer"));
    let inner = wrong_order.enter(point_literal(b"inner"));
    wrong_order.leave(outer, &[]);
    wrong_order.leave(inner, &[]);
    let _nesting_error = wrong_order
        .snapshot()
        .expect_err("invalid observation must fail");
}
