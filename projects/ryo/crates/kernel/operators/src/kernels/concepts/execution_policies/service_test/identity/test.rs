//! A second worker must never pick up the first worker's policies.
use super::super::availability;
use crate::kernels::concepts::execution_policies::factory;
use crate::kernels::concepts::execution_policies::interface::DispatchPolicies;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::partition_binding::schema::SlotAvailability;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::select_order;
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::{inputs, native_keyed, native_tables, writers};
use crate::run::service_test as worker_tests;
use crate::run::service_test::Calls;
use crate::run::service_test::ScanRecorder;
use crate::run::types::{FileBuffers, NodeTable, Publication};
use crate::run_factory;
use crate::test_tables::Store;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::ptr;

#[test]
fn independent_policy_sets_keep_their_own_installations_and_probes() {
    let first = Recorder::default();
    let second = Recorder::default();
    let tables = native_tables::factory::new(Off, writers::factory::new(Off));
    let first_scans = run_factory::execution(
        ScanRecorder {
            scope: "first",
            events: first.clone(),
        },
        crate::kernel_fixture::symbols(Off),
    );
    let second_scans = run_factory::execution(
        ScanRecorder {
            scope: "second",
            events: second.clone(),
        },
        crate::kernel_fixture::symbols(Off),
    );
    let left = factory::new(
        Off,
        run_factory::evaluator(first.clone()),
        inputs::factory::new(Off, tables.clone(), writers::factory::new(Off)),
        native_keyed::factory::new(Off, tables.clone()),
        DispatchPolicies {
            execution: crate::kernels::concepts::kernel_execution::factory::new(Off),
            restricted: crate::kernels::concepts::restricted::factory::new(Off),
            paths: crate::kernels::concepts::selection_paths::factory::new(Off),
            seeded: crate::kernels::concepts::seeded_projection::factory::new(Off),
            activation: crate::active_kernel::factory::new(Off),
            order: select_order::factory::new(Off),
            standard: crate::kernels::concepts::execute::factory::new(
                Off,
                crate::kernels::concepts::traversal::factory::new(Off),
            ),
        },
        second_scans.scans().clone(),
        writers::factory::new(Off),
    );
    let right = factory::new(
        Off,
        run_factory::evaluator(second.clone()),
        inputs::factory::new(Off, tables.clone(), writers::factory::new(Off)),
        native_keyed::factory::new(Off, tables),
        DispatchPolicies {
            execution: crate::kernels::concepts::kernel_execution::factory::new(Off),
            restricted: crate::kernels::concepts::restricted::factory::new(Off),
            paths: crate::kernels::concepts::selection_paths::factory::new(Off),
            seeded: crate::kernels::concepts::seeded_projection::factory::new(Off),
            activation: crate::active_kernel::factory::new(Off),
            order: select_order::factory::new(Off),
            standard: crate::kernels::concepts::execute::factory::new(
                Off,
                crate::kernels::concepts::traversal::factory::new(Off),
            ),
        },
        first_scans.scans().clone(),
        writers::factory::new(Off),
    );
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
    worker_tests::publisher(service.evaluator(), &mut frame).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(NodeTable::from((&frame, node)), NodeTable::Empty));
    assert_eq!(
        availability(service.scans().partitions(), &frame, node),
        SlotAvailability::Occupied
    );
    assert!(ptr::eq(service.evaluator(), evaluator));
    assert!(ptr::eq(service.scans(), scans));
}
