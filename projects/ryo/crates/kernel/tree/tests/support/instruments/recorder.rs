//! File-local observer retaining the order of both sides of each span.
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Arc, Mutex};
#[derive(Clone, Default)]
pub(crate) struct PointLog(pub Arc<Mutex<Vec<(&'static str, bool)>>>);
impl Instruments for PointLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0
            .lock()
            .expect("observations")
            .push((point.into(), true));
        point
    }
    fn leave(&self, start: PointName, counts: &[MeasurementCount]) {
        assert_eq!(counts, []);
        self.0
            .lock()
            .expect("observations")
            .push((start.into(), false));
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {
        panic!("the location contract has no outcomes");
    }
}
