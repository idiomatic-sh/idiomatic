//! Primary reads count each open once, even across multiple readiness checks.
use super::super::Probes;
use crate::kernels::concepts::execute::schema::{AntiPhase, AntiProbeState, KernelMode, ProbeSpan};
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::constants::ANTI_PROBE;
use crate::kernels::service_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::{Store, TestTable};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments as _, Off};
use std::cell::OnceCell;

#[test]
fn count_once_and_consume_once() {
    let mut work = super::super::projection(&[&[3], &[8], &[3]]);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let probes = Probes(Recorder::default());
    assert_eq!(probes.completed(), Some(0));
    let recorded_worker = |observed: &Probes| {
        service_test::worker(crate::kernel_fixture::symbols(Off), observed.0.clone())
    };
    check(
        &mut super::super::super::interface_test::open(&recorded_worker(&probes), &mut frame),
        &probes,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelInputsServicePort<'r, Store, Recorder>
         ),
    probes: &Probes,
) {
    let node = service.frame().node;
    let mut state = super::super::pending();
    assert_eq!(service.frame().rows_in, 0_u64.into());
    assert_eq!(
        service.ensure_primary(node, 1.into(), &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.ensure_nonempty_primary(node, 1.into(), &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(service.ensure_primary(node, 0.into(), &mut state), Ok(None));
    assert_eq!(
        service.ensure_nonempty_primary(node, 0.into(), &mut state),
        Ok(None)
    );
    assert_eq!(service.frame().rows_in, 3_u64.into());
    let (shape, _, _) = service_test::unary();
    let expected = TestTable::from_rows(&shape, &[&[3], &[8], &[3]]);
    assert_eq!(service.take_primary(), Ok(expected.reader()));
    assert_eq!(service.take_primary(), Err(OperatorFault::MissingInput));
    let slot = OnceCell::new();
    assert_eq!(
        service.pull_ready(node, 1.into(), &slot),
        Err(OperatorFault::MissingInput)
    );
    assert!(slot.get().is_none());
    assert_eq!(
        service.pull_ready(node, 0.into(), &slot),
        Ok(expected.reader())
    );
    assert_eq!(service.frame().rows_in, 6_u64.into());
    assert_eq!(
        slot.get().unwrap().rows_as_words(),
        [vec![3], vec![8], vec![3]]
    );
    let slots = [const { OnceCell::new() }; 2];
    assert_eq!(
        service.pull_all(node, &slots[..1]),
        Ok(vec![expected.reader()])
    );
    assert_eq!(service.frame().rows_in, 9_u64.into());
    let extra = [const { OnceCell::new() }; 2];
    assert_eq!(
        service.pull_all(node, &extra),
        Err(OperatorFault::MissingInput)
    );
    // Reading the first input succeeded and counts toward work performed.
    // The missing second input must not be filled or counted.
    assert_eq!(service.frame().rows_in, 12_u64.into());
    assert_eq!(
        extra[0].get().unwrap().rows_as_words(),
        [vec![3], vec![8], vec![3]]
    );
    assert!(extra[1].get().is_none());

    let completed = Some(1);
    state.mode = KernelMode::Antijoin(AntiProbeState {
        span: ProbeSpan::Open(probes.0.enter(ANTI_PROBE.into())),
        phase: AntiPhase::Unwind { current: None },
        stack: Vec::new(),
    });
    assert_ne!(probes.completed(), completed);
    service.leave_probe(&mut state);
    assert_eq!(probes.completed(), completed);
    assert!(matches!(
        state.mode,
        KernelMode::Antijoin(AntiProbeState {
            span: ProbeSpan::Closed,
            ..
        })
    ));
}
