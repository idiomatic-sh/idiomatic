//! Both terminal paths close the worker's outstanding probe exactly once.
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::constants::ANTI_PROBE;
use crate::kernels::service_test;
use crate::test_tables::Store;
use instrumentation::recording::{Recorder, RecordingError};
use instrumentation::{Instruments as _, Off, PointName};
use std::cell::OnceCell;

struct Probes(Recorder);

impl Probes {
    // Dropping a span start leaves OpenSpans. Only its originating recorder can close it.
    fn completed(&self) -> Option<u64> {
        match self.0.snapshot() {
            Err(RecordingError::OpenSpans) => None,
            Err(error) => panic!("invalid probe recording: {error:?}"),
            Ok(snapshot) => {
                let name: &'static str = PointName::from(ANTI_PROBE).into();
                Some(snapshot.threads[&std::thread::current().id()].points[name].calls)
            }
        }
    }
}

#[test]
fn close_the_selected_workers_probes() {
    let mut work = super::super::projection(&[&[3]]);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let probes = Probes(Recorder::default());
    let recorded_worker = |observed: &Probes| {
        service_test::worker(ryo_symbols::factory::new(Off), observed.0.clone())
    };
    check(
        &mut super::super::super::factory::new(&recorded_worker(&probes), &mut frame),
        &probes,
    );
}

fn check<'r>(
    service: &mut (
             impl KernelInputsServicePort<'r, Store, Recorder>
             + KernelDispatchServicePort<'r, Store, Recorder>
         ),
    probes: &Probes,
) {
    let first = Some(1);

    let mut state = super::super::pending();
    state.probe_span = Some(probes.0.enter(ANTI_PROBE.into()));
    assert_ne!(probes.completed(), first);
    service.leave_probe(&mut state);
    assert_eq!(probes.completed(), first);
    assert!(state.probe_span.is_none());
    service.leave_probe(&mut state);
    assert_eq!(probes.completed(), first);

    state.probe_span = Some(probes.0.enter(ANTI_PROBE.into()));
    assert_eq!(probes.completed(), None);
    service.abort_kernel(state);
    assert_eq!(probes.completed(), Some(2));
}
