//! Both terminal paths close the worker's outstanding probe exactly once.
use super::super::Probes;
use crate::kernels::concepts::execute::schema::{AntiPhase, AntiProbeState, KernelMode, ProbeSpan};
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::constants::ANTI_PROBE;
use crate::kernels::service_test;
use crate::test_tables::Store;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments as _, Off};
use std::cell::OnceCell;

#[test]
fn close_the_selected_workers_probes() {
    let mut work = super::super::projection(&[&[3]]);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let probes = Probes(Recorder::default());
    let recorded_worker = |observed: &Probes| {
        service_test::worker(crate::kernel_fixture::symbols(Off), observed.0.clone())
    };
    check(
        &mut super::super::super::interface_test::open(&recorded_worker(&probes), &mut frame),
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
    state.mode = KernelMode::Antijoin(AntiProbeState {
        span: ProbeSpan::Open(probes.0.enter(ANTI_PROBE.into())),
        phase: AntiPhase::Unwind { current: None },
        stack: Vec::new(),
    });
    assert_ne!(probes.completed(), first);
    service.leave_probe(&mut state);
    assert_eq!(probes.completed(), first);
    assert!(matches!(
        state.mode,
        KernelMode::Antijoin(AntiProbeState {
            span: ProbeSpan::Closed,
            ..
        })
    ));
    service.leave_probe(&mut state);
    assert_eq!(probes.completed(), first);

    state.mode = KernelMode::Antijoin(AntiProbeState {
        span: ProbeSpan::Open(probes.0.enter(ANTI_PROBE.into())),
        phase: AntiPhase::Unwind { current: None },
        stack: Vec::new(),
    });
    assert_eq!(probes.completed(), None);
    service.abort_kernel(state);
    assert_eq!(probes.completed(), Some(2));
}
