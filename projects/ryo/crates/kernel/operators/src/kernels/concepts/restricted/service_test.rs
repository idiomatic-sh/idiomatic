//! Table storage belongs to the worker across successful and refused probes.
use super::interface::RestrictedServicePort;
use crate::kernels::concepts::keyed::schema::PendingAnti;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::run::types::FileBuffers;
use crate::test_kernels::PriorTrace;
use crate::test_tables::{PORTS, PortCall, Store};
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use std::ops::Index;
use std::sync::Arc;
use std::thread;

fn check(
    mut service: impl RestrictedServicePort<Store<true>>,
    shape: &Shape,
    frame: PendingAnti<'_, Store<true>>,
) {
    let node = frame.id;
    let address = Arc::as_ptr(frame.left.as_ref()).addr();
    let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
    assert!(matches!(
        service.unwind_anti_frame(frame),
        Err(OperatorFault::MissingInput)
    ));
    assert_eq!(
        PORTS.take().expect("active trace"),
        vec![PortCall::Release(address)]
    );
    let empty = service.empty_table_of(node, shape).unwrap();
    assert_eq!(empty.rows_as_words(), Vec::<Vec<u64>>::new());
}

#[test]
fn refusing_an_unavailable_right_releases_the_left_and_keeps_the_worker_usable() {
    let anti = test_operations::workload(OperatorName::Antijoin, 3, Off).unwrap();
    let node = Index::index(anti.plan.as_ref(), anti.node);
    let OperatorCall::Antijoin(args) = &node.call else {
        panic!("expected antijoin")
    };
    let left = anti.input.tables[0].clone();
    let frame = PendingAnti {
        id: anti.node,
        node,
        args,
        left,
    };
    let kit = Recorder::default();
    let owner = test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let mut buffers = FileBuffers::from(Store::<true>::default());
    check(
        super::factory::new(&kit, &owner, &mut buffers, &[]),
        &node.shape,
        frame,
    );
    let snap = kit.snapshot().unwrap();
    let point = &snap.threads[&thread::current().id()].points["ryo_operators::kernels::concepts::restricted::service::empty_table_of"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}
