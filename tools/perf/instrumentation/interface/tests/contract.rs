//! Public API behavior observed by a consumer with its own units.
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, Off, OutcomeName, PointName, PullPoint,
    Unmeasured, count_literal, outcome_literal, point_literal,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Witness {
    entries: Arc<Mutex<Vec<(PointName, u32)>>>,
    exits: Arc<Mutex<Vec<Vec<MeasurementCount>>>>,
}

impl Instruments for Witness {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.entries
            .lock()
            .unwrap()
            .push((point, std::panic::Location::caller().line()));
        point
    }
    fn enter_pull(&self, point: PullPoint) -> PointName {
        self.entries
            .lock()
            .unwrap()
            .push((point.name(), point.location().line()));
        point.name()
    }
    fn leave(&self, _: PointName, counts: &[MeasurementCount]) {
        self.exits.lock().unwrap().push(counts.to_vec());
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

#[test]
fn caller_owns_names_and_quantities() {
    const POINT: PointName = point_literal(b"scanner");
    const SCANNED: CountName = count_literal(b"files_scanned");
    const SKIPPED: CountName = count_literal(b"files_skipped");
    const DONE: OutcomeName = outcome_literal(b"done");
    let tool = Witness::default();
    let other = tool.clone();
    std::thread::spawn(move || {
        let start = other.enter(POINT);
        other.outcome(POINT, DONE);
        other.leave(
            start,
            &[
                MeasurementCount {
                    name: SCANNED,
                    value: u64::MAX.into(),
                },
                MeasurementCount {
                    name: SKIPPED,
                    value: 0.into(),
                },
            ],
        );
    })
    .join()
    .unwrap();
    tool.leave(tool.enter(POINT), &[]);
    let observed = tool.exits.lock().unwrap();
    assert_eq!(observed[0][0].name, CountName::from("files_scanned"));
    assert_eq!(u64::from(observed[0][0].value), u64::MAX);
    assert_eq!(<&str>::from(observed[0][1].name), "files_skipped");
    assert_eq!(observed[0][1].value, CountAmount::from(0));
    assert_eq!(observed[1], []);
    assert_eq!(<&str>::from(POINT), "scanner");
    assert_eq!(<&str>::from(DONE), "done");
}

#[test]
fn the_default_instrument_and_its_start_have_no_storage() {
    assert_eq!(size_of::<Off>(), 0);
    assert_eq!(size_of::<Unmeasured>(), 0);
    let start: Unmeasured = Off.enter("scanner".into());
    Off.leave(start, &[]);
}

#[test]
#[should_panic(expected = "instrumentation names must be valid UTF-8")]
fn malformed_names_are_refused() {
    let _name = count_literal(&[0xff]);
}

#[test]
fn ordinary_observers_run_a_leaf_once_without_opening_a_span() {
    let observer = Witness::default();
    let mut calls = 0;
    let answer = observer.measure_leaf(PointName::from("lookup"), || {
        calls += 1;
        Err::<(), _>("missing")
    });
    assert_eq!(answer, Err("missing"));
    assert_eq!(calls, 1);
    assert!(observer.exits.lock().unwrap().is_empty());
}

#[test]
fn ordinary_observers_record_a_dispatched_component_with_its_counts() {
    let observer = Witness::default();
    let counts = [MeasurementCount {
        name: CountName::from("rows"),
        value: 7.into(),
    }];
    let mut calls = 0;
    let answer = observer.measure_component(PointName::from("fill"), &counts, || {
        calls += 1;
        42
    });
    assert_eq!(calls, 1);
    assert_eq!(answer, 42);
    assert_eq!(*observer.exits.lock().unwrap(), [counts]);
}

#[test]
fn span_tracks_its_caller_until_a_partial_iterator_drops() {
    let observer = Witness::default();
    let point = point_literal(b"scan");
    let line = line!() + 1;
    let guard = observer.span(point);
    let mut items = (0..3).map(move |index| {
        let _guard = &guard;
        index + 1
    });
    assert_eq!(*observer.entries.lock().unwrap(), [(point, line)]);
    assert_eq!(items.next(), Some(1));
    assert!(observer.exits.lock().unwrap().is_empty());
    drop(items);
    assert_eq!(*observer.exits.lock().unwrap(), [Vec::new()]);
}

#[test]
fn span_closes_once_on_unwind() {
    let observer = Witness::default();
    let result = std::panic::catch_unwind(|| {
        let _guard = observer.span(point_literal(b"scan"));
        panic!("interrupted scan");
    });
    assert!(result.is_err());
    assert_eq!(*observer.exits.lock().unwrap(), [Vec::new()]);
}

#[test]
fn pulls_are_lazy_balanced_and_bound_to_the_producer() {
    let observer = Witness::default();
    let point = point_literal(b"scan");
    let line = line!() + 1;
    let mut items = observer.measure_pulls(point, 3..5);
    assert_eq!(items.size_hint(), (2, Some(2)));
    assert!(observer.entries.lock().unwrap().is_empty());
    assert_eq!(items.next(), Some(3));
    assert_eq!(items.size_hint(), (1, Some(1)));
    assert_eq!(observer.exits.lock().unwrap().len(), 1);
    assert_eq!(items.next(), Some(4));
    assert_eq!(observer.exits.lock().unwrap().len(), 2);
    assert_eq!(items.next(), None);
    assert_eq!(items.next(), None);
    assert_eq!(items.size_hint(), (0, Some(0)));
    assert_eq!(*observer.entries.lock().unwrap(), [(point, line); 3]);
    assert_eq!(observer.exits.lock().unwrap().len(), 3);
}

#[test]
fn stopping_early_avoids_extra_pulls_and_leaves_no_span_open() {
    let observer = Witness::default();
    let point = point_literal(b"scan");
    drop(observer.measure_pulls(point, 0..3));
    let mut source = 0..3;
    let mut items = observer.measure_pulls(point, &mut source);
    assert_eq!(items.next(), Some(0));
    assert_eq!(observer.exits.lock().unwrap().len(), 1);
    drop(items);
    assert_eq!(source.next(), Some(1));
    assert_eq!(observer.entries.lock().unwrap().len(), 1);
    assert_eq!(observer.exits.lock().unwrap().len(), 1);
}

#[test]
fn an_interrupted_pull_closes_its_span() {
    let observer = Witness::default();
    let result = std::panic::catch_unwind(|| {
        let source = std::iter::from_fn(|| -> Option<()> { panic!("interrupted") });
        observer
            .measure_pulls(point_literal(b"scan"), source)
            .next()
    });
    assert!(result.is_err());
    assert_eq!(observer.entries.lock().unwrap().len(), 1);
    assert_eq!(observer.exits.lock().unwrap().len(), 1);
}

#[test]
fn counted_leaves_are_invisible_unless_requested() {
    let observer = Witness::default();
    let point = point_literal(b"execute.rule.binding");
    let counts = [MeasurementCount {
        name: "rule_ordinal".into(),
        value: 7.into(),
    }];
    let mut calls = 0;
    let result = observer.measure_leaf_with_counts(point, &counts, || {
        calls += 1;
        Off.measure_leaf_with_counts(point, &counts, || String::from("answer"))
    });
    assert_eq!(result, "answer");
    assert_eq!(calls, 1);
    assert!(observer.entries.lock().unwrap().is_empty());
    assert!(observer.exits.lock().unwrap().is_empty());
}

#[cfg(feature = "recording")]
#[test]
fn counted_leaf_preserves_the_recorded_inventory() {
    let recorder = instrumentation::recording::Recorder::default();
    let parent = point_literal(b"execute.rule.frame");
    recorder.measure(parent, || {
        recorder.measure_leaf_with_counts(
            point_literal(b"execute.rule.binding"),
            &[MeasurementCount {
                name: "rule_ordinal".into(),
                value: 1.into(),
            }],
            || (),
        );
    });
    let inventory = recorder.snapshot().unwrap();
    let points = &inventory.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    assert_eq!(points["execute.rule.frame"].calls, 1);
    assert!(points["execute.rule.frame"].counts.is_empty());
}
