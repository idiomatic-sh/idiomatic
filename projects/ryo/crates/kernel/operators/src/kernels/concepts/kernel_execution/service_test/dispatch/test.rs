//! Check that a projection rejects a stale owner.
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::service_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::Store;
use instrumentation::Off;
use std::cell::OnceCell;

#[test]
fn resolve_owner_before_publishing() {
    let mut work = super::super::projection(&[&[3], &[8], &[3]]);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(crate::kernel_fixture::symbols(Off), Off);
    check(&mut super::super::super::interface_test::open(
        &owner, &mut frame,
    ));
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
         ),
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];
    let step = node.binding.as_deref().unwrap();
    let owner = frame.node;
    frame.node = u32::MAX.into();
    assert_eq!(
        service.step_kernel(node, step, &mut super::super::pending()),
        Err(OperatorFault::NotRun)
    );
    super::super::prepare_output(service, owner);
    assert_eq!(
        service.step_kernel(node, step, &mut super::super::pending()),
        Ok(KernelProgress::Done)
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = &service.frame().output else {
        panic!("projection must publish rows")
    };
    assert_eq!(rows.rows_as_words(), [vec![3], vec![8]]);
}
