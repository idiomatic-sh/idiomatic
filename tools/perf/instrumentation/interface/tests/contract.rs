//! Public API behavior observed by a consumer with its own units.
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, Off, OutcomeName, PointName, Unmeasured,
    count_literal, outcome_literal, point_literal,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Witness(Arc<Mutex<Vec<Vec<MeasurementCount>>>>);

impl Instruments for Witness {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        point
    }
    fn leave(&self, _: PointName, counts: &[MeasurementCount]) {
        self.0.lock().unwrap().push(counts.to_vec());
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
    let observed = tool.0.lock().unwrap();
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
    assert!(observer.0.lock().unwrap().is_empty());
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
    assert_eq!(*observer.0.lock().unwrap(), [counts]);
}
