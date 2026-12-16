//! A second worker must never pick up the first worker's policies.
use super::super::availability;
use crate::builder;
use crate::compare::service_test::Calls;
use crate::kernels::concepts::execution_policies::factory;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::partition_binding::schema::SlotAvailability;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::select_order;
use crate::operator_catalog::concepts::columns::service_test::ScanRecorder;
use crate::prepare::types::StepScope;
use crate::run::concepts::evaluate::interface::EvaluateServicePort as _;
use crate::run::concepts::{evaluate, inputs, native_keyed, native_tables, writers};
use crate::run::types::{FileBuffers, NodeTable, Publication};
use crate::test_tables::Store;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::ptr;

#[test]
fn independent_policy_sets_keep_their_own_installations_and_probes() {
    let first = Recorder::default();
    let second = Recorder::default();
    let tables = native_tables::factory::new(Off);
    let first_scans = builder::execution(
        ScanRecorder {
            scope: "first",
            events: first.clone(),
        },
        ryo_symbols::factory::new(Off),
    );
    let second_scans = builder::execution(
        ScanRecorder {
            scope: "second",
            events: second.clone(),
        },
        ryo_symbols::factory::new(Off),
    );
    let left = factory::new(
        Off,
        evaluate::factory::new(first.clone()),
        inputs::factory::new(Off, tables.clone()),
        native_keyed::factory::new(Off, tables.clone()),
        select_order::factory::new(Off),
        second_scans.scans().clone(),
        writers::factory::new(Off),
    );
    let right = factory::new(
        Off,
        evaluate::factory::new(second.clone()),
        inputs::factory::new(Off, tables.clone()),
        native_keyed::factory::new(Off, tables),
        select_order::factory::new(Off),
        first_scans.scans().clone(),
        writers::factory::new(Off),
    );
    assert!(!ptr::eq(left.evaluator(), right.evaluator()));
    assert!(!ptr::eq(left.scans(), right.scans()));
    let install = "ryo_operators::run::service::install";
    let slots = "ryo_operators::kernels::concepts::partition_binding::service::slots";
    check(&left);
    assert_eq!(first, Calls(install, 1));
    assert_eq!(first, Calls(slots, 0));
    assert_eq!(second, Calls(install, 0));
    assert_eq!(second, Calls(slots, 2));
    check(&right);
    assert_eq!(first, Calls(install, 1));
    assert_eq!(first, Calls(slots, 2));
    assert_eq!(second, Calls(install, 1));
    assert_eq!(second, Calls(slots, 2));
}

fn check(service: &impl ExecutionPoliciesServicePort) {
    let mut frame = FileBuffers::from(Store::<false>::default());
    let node = 0.into();
    let evaluator = service.evaluator();
    let scans = service.scans();
    assert_eq!(
        availability(scans.partitions(), &frame, node),
        SlotAvailability::Vacant
    );
    service.evaluator().install(
        &mut frame,
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(frame.table(node), NodeTable::Empty));
    assert_eq!(
        availability(service.scans().partitions(), &frame, node),
        SlotAvailability::Occupied
    );
    assert!(ptr::eq(service.evaluator(), evaluator));
    assert!(ptr::eq(service.scans(), scans));
}
