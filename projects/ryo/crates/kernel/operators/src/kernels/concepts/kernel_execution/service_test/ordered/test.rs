//! A failed write must leave the same execution available for a fresh set loan.
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::service_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_operations;
use crate::test_tables::Store;
use instrumentation::Off;
use std::cell::OnceCell;
use std::ptr;

#[test]
fn output_slot_is_shared_across_loans() {
    let mut work = test_operations::workload(OperatorName::Rows, 3, Off).unwrap();
    let owner = service_test::worker(crate::kernel_fixture::symbols(Off), Off);
    let recipe = owner
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    check(
        &mut super::super::super::interface_test::open(&owner, &mut frame),
        &owner,
        &recipe,
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = frame.output else {
        panic!("the execution must own the recovered rows")
    };
    assert_eq!(rows.rows_as_words(), [[1], [2], [3]]);
}

fn check<'scope, 'r, E, W>(service: &mut E, owner: &W, recipe: &PreparedStep)
where
    E: KernelExecutionServicePort<'scope, 'r, Store = Store, Worker = W>,
    W: OrderedSetsBindingServicePort + 'scope,
{
    assert!(ptr::eq(service.worker(), owner));
    let node = service.frame().node;
    assert_eq!(
        W::Session::from((service.worker().set_policy(), service.frame())).rows(recipe),
        Err(OperatorFault::NotRun)
    );
    super::super::prepare_output(service, node);
    assert_eq!(
        W::Session::from((service.worker().set_policy(), service.frame())).rows(recipe),
        Ok(())
    );
    assert!(ptr::eq(service.worker(), owner));
    assert_eq!(service.frame().rows_in, 0_u64.into());
}
