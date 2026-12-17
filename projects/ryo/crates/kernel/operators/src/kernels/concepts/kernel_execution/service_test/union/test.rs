//! Check that union rejects a stale owner.
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::service_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use std::cell::OnceCell;

#[test]
fn resolve_owner_before_publishing() {
    let mut work = crate::test_operations::workload(OperatorName::Union, 3, Off).unwrap();
    let mut expected = work.input.tables[0].rows_as_words();
    // Overlap one complete row. The final row must come from the second source.
    let mut unique = expected[1].clone();
    unique[0] = 42;
    work.input.tables[1] =
        TestTable::from_rows(&crate::test_operations::schema(), &[&expected[0], &unique]);
    assert!(!expected.contains(&unique));
    expected.push(unique);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(crate::kernel_fixture::symbols(Off), Off);
    check(
        &mut super::super::super::interface_test::open(&owner, &mut frame),
        &expected,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
         ),
    expected: &[Vec<u64>],
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];
    let step = node.binding.as_deref().unwrap();
    let owner = frame.node;
    frame.node = u32::MAX.into();
    assert_eq!(
        service.step_union(node, step, &mut super::super::pending()),
        Err(OperatorFault::NotRun)
    );
    super::super::prepare_output(service, owner);
    assert_eq!(
        service.step_union(node, step, &mut super::super::pending()),
        Ok(KernelProgress::Done)
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = &service.frame().output else {
        panic!("union must publish rows")
    };
    assert_eq!(rows.rows_as_words(), expected);
}
